#include "frame.h"
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/mir/frame.h"
#include "sema/mir/held.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/dynamic.h"
#include "sema/types/frame.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct PathStep PathStep;
struct PathStep {
    Function *function;
    const Node *at;
    PathStep *outer;
};
typedef struct {
    Checked *checked;
    Arena *arena;
    Scratch scratch;
    PathStep *step;
    // Nothing is told: another walk finds what is wrong.
    bool quiet;
    // Of what one package reaches, that package and the tables, the first met first.
    const Package *package;
    VTable *tables;
    // The records whose layout has the rooms of runs in it, each after those it holds.
    Record *settled, **settled_tail;
} Frames;

static bool frame(Frames *frames, Function *f);

static const char *item_name(const Function *f) {
    const Function *master = f->origin ? f->origin : f;
    if (!master->enclosing) {
        return master->name;
    }
    const Function *parent = master->enclosing;
    return master->qualified + strlen(parent->qualified) - strlen(parent->name);
}

static bool cycle(Frames *frames, const Function *f) {
    const PathStep *start = frames->step;
    size_t count = 0;
    while (start && start->function != f) {
        ++count;
        start = start->outer;
    }
    assert(start);
    bool told = frames->quiet;
    for (const PathStep *p = frames->step; p != start->outer; p = p->outer) {
        told = told || p->function->ring_told;
    }
    if (told) {
        return false;
    }
    for (PathStep *p = frames->step; p != start->outer; p = p->outer) {
        p->function->ring_told = true;
    }
    Arena *arena = frames->arena;
    Note *notes = NEW(arena, Note, count);
    size_t left = count;
    for (const PathStep *p = frames->step; p != start; p = p->outer) {
        notes[--left] = (Note){.file = &p->function->module->syntax->file,
                               .span = span_of(p->at),
                               .text = COMBINE(arena, "`", item_name(p->function), "` waits here")};
    }
    const char *reason = "` waits here for a run of itself, which its state would hold: that of an "
                         "`async` closure in a `Box` is on the heap";
    diagnose(f->module->syntax, (Problem){.span = span_of(start->at),
                                          .text = COMBINE(arena, "`", item_name(f), reason),
                                          .notes = notes,
                                          .note_count = count});
    return false;
}

static bool too_large(const Frames *frames, const Function *f) {
    if (frames->quiet) {
        return false;
    }
    Syntax *s = f->module->syntax;
    const Token *at = f->node->kind == N_CLOSURE ? f->node->first : token_of(f->node, R_NAME);
    if (!at) {
        at = f->node->first;
    }
    assert(at);
    diagnose(s,
             (Problem){.span = at->span,
                       .text = COMBINE(
                           s->arena, "what `", copy_text(s->arena, spelling(s, at)),
                           "` holds as it waits is too large: a value has less than 2^63 bytes")});
    return false;
}

// A record without one says so, as many types may hold it.
static Function *run_in(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    Record *r = record_if_any(type) ? type.data.record : NULL;
    if (!r || r->has_no_run) {
        return NULL;
    }
    if (r->closure && r->closure->waits) {
        return r->closure;
    }
    for (size_t i = 0; i < r->count; ++i) {
        Function *found = run_in(r->members[i].type);
        if (found) {
            return found;
        }
    }
    r->has_no_run = true;
    return NULL;
}

static bool settle(Frames *frames, Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    Record *r = record_if_any(type) ? type.data.record : NULL;
    if (!r || r->layout.state != LAID_OUT || r->settled || !names_room(type)) {
        return !r || r->layout.state != TOO_LARGE;
    }
    for (size_t i = 0; i < r->count; ++i) {
        if (!settle(frames, r->members[i].type)) {
            return false;
        }
    }
    if (r->closure && r->closure->waits) {
        Function *f = function_instance(frames->arena, r->closure, r->generics);
        if (f->mir && f->queued && (!frames->package || f->walked_for == frames->package)) {
            if (!frame(frames, f)) {
                return false;
            }
            r->run = f->mir->run;
        }
    }
    r->settled = true;
    *frames->settled_tail = r;
    frames->settled_tail = &r->next_settled;
    if (layout_fields(r) == TOO_LARGE) {
        Function *closure = run_in(type);
        assert(closure);
        return too_large(frames, closure);
    }
    return true;
}

static bool settle_params(Frames *frames, const Function *f) {
    for (size_t i = 0; i < f->arity; ++i) {
        const Type t = f->params[i].type;
        if (!is_closure(t) && !settle(frames, t)) {
            return false;
        }
    }
    return true;
}

static bool waited_for(Frames *frames, const Instruction *i, Layout *callee, Layout *words) {
    const Invocation *call = &i->data.call;
    *words = laid_out(0, 1);
    *callee = laid_out(0, 1);
    if (call->callee->intrinsic == END_TURN) {
        return true;
    }
    if (!call_by_table(i)) {
        if (!frame(frames, call->callee)) {
            return false;
        }
        *callee = call->callee->mir->run->layout;
        return true;
    }
    if (call->kind == CALL_VALUE) {
        *words = laid_out(16, 8);
        return true;
    }
    *words = laid_out(8, 8);
    *callee = laid_out(ASYNC_STATE_BYTES, ASYNC_STATE_BYTES);
    Type object = i->args[0].type;
    if (reference(object)) {
        object = *element_of(object);
    }
    object.threads = LOCAL_ONLY;
    for (const VTable *t = frames->package ? frames->tables : frames->checked->tables; t;
         t = frames->package ? t->next_walked : t->next) {
        if (!same_type(t->object, object)) {
            continue;
        }
        Function *method = t->methods[call->method_slot];
        if (!frame(frames, method)) {
            return false;
        }
        const Layout layout = method->mir->run->layout;
        if (layout.size > callee->size) {
            callee->size = layout.size;
        }
        if (layout.alignment > callee->alignment) {
            callee->alignment = layout.alignment;
        }
    }
    return true;
}

typedef struct {
    // The result is what the caller reads, where it is copied from its local.
    enum { ROOM_LOCAL, ROOM_WAIT, ROOM_RESULT } kind;
    size_t index, order;
    Layout layout;
    size_t start, end;
} Room;

typedef struct {
    // `taken` is in the order of the starts, so one pass places a room.
    Room *rooms, *taken;
    size_t count, placed;
    Layout whole;
    RunFrame *run;
    const Held *held;
} Placing;

static int largest_first(const void *left, const void *right) {
    const Room *a = left, *b = right;
    if (a->layout.size != b->layout.size) {
        return a->layout.size > b->layout.size ? -1 : 1;
    }
    return (a->order > b->order) - (a->order < b->order);
}

static bool apart(const Placing *p, const Room *a, const Room *b) {
    if (b->kind == ROOM_RESULT) {
        return a->kind == ROOM_LOCAL && !a->index;
    }
    if (a->kind == ROOM_LOCAL && b->kind == ROOM_LOCAL) {
        return held_together(p->held, p->run, a->index, b->index);
    }
    if (a->kind == ROOM_WAIT && b->kind == ROOM_WAIT) {
        return false;
    }
    return a->kind == ROOM_LOCAL ? held_during(p->held, p->run, a->index, b->index)
                                 : held_during(p->held, p->run, b->index, a->index);
}

static void take(Placing *p, Room room) {
    size_t at = p->placed++;
    while (at > 0 && p->taken[at - 1].start > room.start) {
        p->taken[at] = p->taken[at - 1];
        --at;
    }
    p->taken[at] = room;
}

static bool set_start(Room *room, size_t start) {
    room->start = align_up(start, room->layout.alignment);
    if (room->start > INT64_MAX || room->layout.size > INT64_MAX - room->start) {
        return false;
    }
    room->end = room->start + room->layout.size;
    return true;
}

static bool place_room(Placing *p, Room room) {
    if (!set_start(&room, ASYNC_STATE_BYTES)) {
        return false;
    }
    for (size_t i = 0; i < p->placed && p->taken[i].start < room.end; ++i) {
        const Room *taken = &p->taken[i];
        if (room.start < taken->end && apart(p, &room, taken) && !set_start(&room, taken->end)) {
            return false;
        }
    }
    take(p, room);
    if (room.end > p->whole.size) {
        p->whole.size = room.end;
    }
    if (room.layout.alignment > p->whole.alignment) {
        p->whole.alignment = room.layout.alignment;
    }
    if (room.kind == ROOM_LOCAL) {
        p->run->locals[room.index].offset = room.start;
    } else {
        Wait *w = &p->run->waits[room.index];
        w->callee = room.start;
        w->words += room.start;
        if (w->copies) {
            for (size_t i = 0; i < w->block->last->arg_count; ++i) {
                if (w->copies[i] != SIZE_MAX) {
                    w->copies[i] += room.start;
                }
            }
        }
    }
    return true;
}

static void add_room(Placing *p, Room room) {
    room.order = p->count;
    p->rooms[p->count++] = room;
}

static bool place_locals(Frames *frames, Placing *p, Function *f) {
    RunFrame *run = p->run;
    const Local **locals =
        (const Local **)NEW(&frames->scratch.arena, const Local *, f->mir->count);
    for (const Local *l = f->mir->locals; l; l = l->next) {
        locals[l->slot] = l;
    }
    for (size_t i = 0; i < run->wait_count; ++i) {
        frames->step->at = run->waits[i].block->last->at->node;
        for (const HeldLocal *h = p->held->at[i]; h; h = h->next) {
            const size_t slot = h->slot;
            Spot *spot = &run->locals[slot];
            if (spot->storage != ON_STACK) {
                continue;
            }
            const Type type = locals[slot]->type;
            if (!settle(frames, type)) {
                return false;
            }
            const Layout layout = layout_of(type);
            if (layout.state != LAID_OUT) {
                return too_large(frames, f);
            }
            if (!layout.size) {
                continue;
            }
            spot->storage = p->held->lent[slot] || layout.size > SAVED_BYTES_MAX ? IN_FRAME : SAVED;
            if (slot && slot <= f->arity) {
                take(p, (Room){.kind = ROOM_LOCAL,
                               .index = slot,
                               .start = spot->offset,
                               .end = spot->offset + layout.size});
            } else {
                add_room(p, (Room){.kind = ROOM_LOCAL, .index = slot, .layout = layout});
            }
        }
    }
    for (size_t slot = 1; slot <= f->arity; ++slot) {
        Spot *spot = &run->locals[slot];
        if (spot->storage != INDIRECT_PARAM) {
            continue;
        }
        if (p->held->waits_of[slot]) {
            take(p, (Room){.kind = ROOM_LOCAL,
                           .index = slot,
                           .start = spot->offset,
                           .end = spot->offset + 8});
        } else {
            spot->storage = INDIRECT_ON_STACK;
        }
    }
    return true;
}

static bool place_waits(Frames *frames, Placing *p, Function *f) {
    RunFrame *run = p->run;
    for (size_t i = 0; i < run->wait_count; ++i) {
        Wait *w = &run->waits[i];
        const Instruction *call = w->block->last;
        frames->step->at = call->at->node;
        Layout room = {0}, words = {0};
        if (!waited_for(frames, call, &room, &words)) {
            return false;
        }
        if (!extend_frame(&room, words, &w->words)) {
            return too_large(frames, f);
        }
        const size_t args = call->arg_count;
        for (size_t j = 0; j < args; ++j) {
            const Type type = wait_parameter(call, j);
            if (!lent_to_run(type) || leaves_local(call->args[j])) {
                continue;
            }
            if (!settle(frames, type)) {
                return false;
            }
            if (!w->copies) {
                w->copies = NEW(frames->arena, size_t, args);
                for (size_t k = 0; k < args; ++k) {
                    w->copies[k] = SIZE_MAX;
                }
            }
            if (!extend_frame(&room, layout_of(type), &w->copies[j])) {
                return too_large(frames, f);
            }
        }
        for (const HeldLocal *h = p->held->at[i]; h; h = h->next) {
            if (run->locals[h->slot].storage == SAVED) {
                ++w->saved_count;
            }
        }
        if (w->saved_count) {
            w->saved = NEW(frames->arena, size_t, w->saved_count);
            size_t count = 0;
            for (const HeldLocal *h = p->held->at[i]; h; h = h->next) {
                if (run->locals[h->slot].storage == SAVED) {
                    w->saved[count++] = h->slot;
                }
            }
        }
        if (room.size) {
            add_room(p, (Room){.kind = ROOM_WAIT, .index = i, .layout = room});
        }
    }
    return true;
}

static bool make_frame(Frames *frames, Function *f) {
    Mir *mir = f->mir;
    RunFrame *run = mir->run;
    if (!settle_params(frames, f) || !settle(frames, f->result)) {
        return false;
    }
    run->locals = NEW(frames->arena, Spot, mir->count);
    memset(run->locals, 0, mir->count * sizeof(Spot));
    Layout given = laid_out(ASYNC_STATE_BYTES, ASYNC_STATE_BYTES);
    for (size_t j = 0; j < f->arity; ++j) {
        const Type type = f->params[j].type;
        const bool lent = lent_to_run(type);
        if (lent) {
            run->locals[j + 1].storage = INDIRECT_PARAM;
        }
        if (!extend_frame(&given, lent ? laid_out(8, 8) : layout_of(type),
                          &run->locals[j + 1].offset)) {
            return too_large(frames, f);
        }
    }
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        if (is_wait(b->last)) {
            ++run->wait_count;
        }
    }
    run->waits = NEW(frames->arena, Wait, run->wait_count);
    size_t nth = 0;
    for (BasicBlock *b = mir->blocks; b; b = b->next) {
        const Instruction *call = b->last;
        if (is_wait(call)) {
            frames->step->at = call->at->node;
            if (!settle_params(frames, call->data.call.callee)) {
                return false;
            }
            run->waits[nth++] = (Wait){.block = b};
        }
    }
    const Held held = held_over_waits(&frames->scratch.arena, f);
    const size_t count = mir->count + run->wait_count;
    Placing p = {.run = run,
                 .held = &held,
                 .whole = laid_out(ASYNC_STATE_BYTES, ASYNC_STATE_BYTES),
                 .rooms = NEW(&frames->scratch.arena, Room, count),
                 .taken = NEW(&frames->scratch.arena, Room, count + 1)};
    Room result = {.kind = ROOM_RESULT, .layout = layout_of(f->result)};
    if (!extend_frame(&p.whole, result.layout, &result.start)) {
        return too_large(frames, f);
    }
    result.end = result.start + result.layout.size;
    take(&p, result);
    if (given.size > p.whole.size) {
        p.whole.size = given.size;
    }
    if (given.alignment > p.whole.alignment) {
        p.whole.alignment = given.alignment;
    }
    if (!place_locals(frames, &p, f) || !place_waits(frames, &p, f)) {
        return false;
    }
    qsort(p.rooms, p.count, sizeof(Room), largest_first);
    for (size_t i = 0; i < p.count; ++i) {
        if (!place_room(&p, p.rooms[i])) {
            return too_large(frames, f);
        }
    }
    p.whole.size = align_up(p.whole.size, p.whole.alignment);
    if (p.whole.size > INT64_MAX) {
        return too_large(frames, f);
    }
    run->layout = p.whole;
    return true;
}

static bool frame(Frames *frames, Function *f) {
    Mir *mir = f->mir;
    if (mir->run) {
        if (mir->run->layout.state == NO_LAYOUT) {
            return cycle(frames, f);
        }
        return mir->run->layout.state == LAID_OUT;
    }
    mir->run = NEW(frames->arena, RunFrame, 1);
    *mir->run = (RunFrame){0};
    PathStep step = {.outer = frames->step, .function = f, .at = f->node};
    frames->step = &step;
    const ScratchMark mark = scratch_mark(&frames->scratch);
    const bool ok = make_frame(frames, f);
    if (!ok) {
        mir->run->layout.state = TOO_LARGE;
    }
    scratch_rewind(&frames->scratch, mark);
    frames->step = step.outer;
    return ok;
}

static void walk(Function ***tail, Function *f, const Package *package) {
    if (f->queued && f->walked_for != package) {
        f->walked_for = package;
        f->next_walked = NULL;
        **tail = f;
        *tail = &f->next_walked;
    }
}

// What the bodies of a package reach, the first met first, and the tables they make.
static Function *walk_package(Frames *frames, const Package *package) {
    Function *first = NULL, **tail = &first;
    VTable **tables = &frames->tables;
    frames->tables = NULL;
    for (Function *f = frames->checked->functions; f; f = f->next) {
        if (!f->origin && !f->enclosing && f->package == package) {
            for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
                walk(&tail, inner, package);
            }
            walk(&tail, f, package);
        }
    }
    for (Function *f = frames->checked->functions; f; f = f->next) {
        if (f->default_of && f->default_of->module->scope->package == package) {
            walk(&tail, f, package);
        }
    }
    for (const Function *f = first; f; f = f->next_walked) {
        for (const ReachedBy *r = f->reaches; r; r = r->next) {
            if (r->function) {
                walk(&tail, r->function, package);
            } else if (r->table->walked_for != package) {
                r->table->walked_for = package;
                r->table->next_walked = NULL;
                *tables = r->table;
                tables = &r->table->next_walked;
            }
        }
    }
    return first;
}

static void forget(Frames *frames) {
    for (Function *f = frames->checked->reached; f; f = f->next_reached) {
        if (f->waits && f->mir) {
            f->mir->run = NULL;
        }
    }
    Record *r = frames->settled;
    frames->settled = NULL;
    frames->settled_tail = &frames->settled;
    while (r) {
        Record *next = r->next_settled;
        r->next_settled = NULL;
        r->settled = false;
        r->run = NULL;
        (void)layout_fields(r);
        r = next;
    }
}

// Whether the types that `f` holds have a layout, each with the rooms of the runs in it: a closure
// is made where no run of it is.
static bool settle_held(Frames *frames, const Function *f) {
    if (!f->mir || !holds_room(f->mir)) {
        return true;
    }
    bool right = true;
    for (const Local *local = f->mir->locals; local; local = local->next) {
        right = settle(frames, local->type) && right;
    }
    for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind == QUERY_LAYOUT) {
                right = settle(frames, *i->data.measured.of) && right;
            }
        }
    }
    return right;
}

static bool settle_owner(Frames *frames, const VTable *t) {
    return !names_room(t->owner) || settle(frames, t->owner);
}

// Tells what is wrong with the frames of what `package` reaches by itself.
static void lay_out_package(Frames *frames, const Package *package) {
    forget(frames);
    frames->package = package;
    Function *first = walk_package(frames, package);
    for (Function *f = first; f; f = f->next_walked) {
        if (f->waits) {
            (void)frame(frames, f);
        }
    }
    for (const Function *f = first; f; f = f->next_walked) {
        (void)settle_held(frames, f);
    }
    for (const VTable *t = frames->tables; t; t = t->next_walked) {
        (void)settle_owner(frames, t);
    }
}

void lay_out_frames(Checked *checked) {
    if (program_has_error(checked->program)) {
        return;
    }
    Arena *arena = checked->program->arena;
    Frames frames = {.checked = checked,
                     .arena = arena,
                     .scratch.arena = {.memory = arena->memory},
                     .quiet = checked->several};
    frames.settled_tail = &frames.settled;
    bool right = true;
    for (Function *f = checked->reached; f; f = f->next_reached) {
        if (f->waits) {
            right = frame(&frames, f) && right;
        }
    }
    for (const Function *f = checked->reached; f; f = f->next_reached) {
        right = settle_held(&frames, f) && right;
    }
    for (const VTable *t = checked->tables; t; t = t->next) {
        right = settle_owner(&frames, t) && right;
    }
    if (right) {
        for (Function *f = checked->reached; f; f = f->next_reached) {
            if (f->mir && holds_room(f->mir)) {
                prepare_frame(f, arena);
            }
        }
        for (const VTable *t = checked->tables; t; t = t->next) {
            if (names_room(t->owner)) {
                set_table_layout(checked, t);
            }
        }
    } else if (checked->several) {
        // The packages that are asked for are no one program, so each is asked by itself where
        // their frames are not right together. As compiler/hype/sema/AGENTS.md has it. Nothing is
        // built then.
        frames.quiet = false;
        for (const Package *p = checked->program->first; p; p = p->following) {
            if (p->role == ROLE_BUILT) {
                lay_out_package(&frames, p);
            }
        }
    }
    arena_clear(&frames.scratch.arena);
}
