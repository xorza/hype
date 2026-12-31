#include "moves.h"
#include "base/arena.h"
#include "destructor.h"
#include "drops.h"
#include "lower.h"
#include "lower_operator.h"
#include "mir.h"
#include "paths.h"
#include "sema/borrowck/loans.h"
#include "sema/drive/instantiate.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/types/variance.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

typedef struct {
    const Expr *use;
    size_t order;
} Read;
// What a drop asks of a path: where it is to be written what the path may hold.
typedef struct Asked Asked;
struct Asked {
    Holding *state;
    const Asked *next;
};
typedef struct {
    const Expr *at;
    size_t order;
} Move;
// Only reads and drops before the first write or move depend on how a block was reached.
struct Effect {
    const BasicBlock *block;
    Read first;
    const Asked *asked;
    Holding final;
    Move moved;
    Effect *previous;
};
typedef struct MovedUse MovedUse;
struct MovedUse {
    const Expr *use;
    Move moved;
    size_t order;
    MovedUse *next;
};
typedef struct {
    Flow *flow;
    Syntax *syntax;
    const BasicBlock *block;
    size_t order, first_block;
    MovedUse *missing;
} Scan;
typedef struct {
    const BasicBlock *block;
    Move moved;
} Edge;
typedef struct {
    const Effect *effect;
    size_t visited;
} BlockState;

static const Expr *place_of(const Expr *use) {
    return use->kind == TAKE ? use->first : use;
}
static void place_name(Buffer *message, const Expr *binding) {
    if (binding->kind == PROJECT) {
        place_name(message, binding->first);
        repeat(message, '.', 1);
        write_string(message, binding->value.member->name);
    } else {
        write_string(message, binding->value.binding->name);
    }
}
static void report_move(Syntax *syntax, const MovedUse *found) {
    static const char here[] = "moved here",
                      earlier_turn[] = "moved here, in an earlier turn of the loop";
    const Expr *binding = place_of(found->use), *moved = place_of(found->moved.at);
    const Span at = span_of(binding->node);
    for (size_t j = 0; j < syntax->problem_count; j++) {
        const Problem *earlier = &syntax->problems[j];
        const bool of_move = earlier->note == here || earlier->note == earlier_turn;
        if (of_move && earlier->span.start == at.start && earlier->span.end == at.end) {
            return;
        }
    }
    Buffer message = {.arena = syntax->arena};
    write_string(&message, "`");
    place_name(&message, moved);
    write_string(&message, "` was moved, and holds no value here");
    repeat(&message, 0, 1);
    diagnose(syntax, (Problem){.span = at,
                               .text = message.data,
                               .note_file = &syntax->file,
                               .note_span = span_of(moved->node),
                               // One that comes no sooner in the body than the use is of a turn
                               // before.
                               .note = found->moved.order < found->order ? here : earlier_turn});
}
static Effect *effect(Scan *scan, Path *path) {
    Effect *old = path->effects;
    if (old && old->block->id >= scan->first_block) {
        return old;
    }
    Effect *current = NEW(scan->flow->arena, Effect, 1);
    *current = (Effect){.block = scan->block, .previous = old};
    path->effects = current;
    return current;
}
static void apply(Scan *scan, const Read *read, Move moved) {
    if (moved.at && read->use) {
        // Propagation visits paths out of order. Keep the first use in MIR order per move.
        for (MovedUse *use = scan->missing; use; use = use->next) {
            if (place_of(use->moved.at)->node == place_of(moved.at)->node) {
                if (use->order > read->order) {
                    use->order = read->order;
                    use->use = read->use;
                    use->moved = moved;
                }
                return;
            }
        }
        MovedUse *use = NEW(scan->flow->scratch, MovedUse, 1);
        *use = (MovedUse){
            .use = read->use, .moved = moved, .order = read->order, .next = scan->missing};
        scan->missing = use;
    }
}
static void observe(Scan *scan, Effect *state, Read read) {
    read.order = scan->order++;
    if (state->final) {
        apply(scan, &read, state->moved);
    } else if (!state->first.use) {
        state->first.use = read.use;
        state->first.order = read.order;
    }
}
static void ask(const Scan *scan, Effect *of, Holding *state) {
    if (of->final) {
        *state = of->final;
        return;
    }
    Asked *asked = NEW(scan->flow->scratch, Asked, 1);
    *asked = (Asked){.state = state, .next = of->asked};
    of->asked = asked;
}
static void use_operand(Scan *scan, Operand arg) {
    if (arg.slot == SIZE_MAX || (!arg.source.use && !arg.moving)) {
        return;
    }
    Flow *flow = scan->flow;
    Path *local = flow->locals[arg.slot];
    if (!local) {
        assert(!arg.moving);
        return;
    }
    const Found found = find_path(local, arg.field);
    const Path *p = found.path;
    const size_t end = found.exact ? p->end : p->index + 1;
    for (size_t j = p->index; j < end; j++) {
        Effect *state = effect(scan, flow->paths[j]);
        if (arg.source.use) {
            observe(scan, state, (Read){.use = arg.source.use});
        }
        if (arg.moving) {
            assert(found.exact);
            state->block = scan->block;
            state->final = EMPTY;
            state->moved = (Move){.at = arg.source.use, .order = scan->order++};
        }
    }
}
static void write_place(Scan *scan, const Instruction *i) {
    Flow *flow = scan->flow;
    Path *local = flow->locals[i->dest];
    if (!local) {
        return;
    }
    if (i->field && i->at && (i->at->kind == BINARY || i->field->kind == DEREF_PATH)) {
        Path *parent = find_path(local, i->field->parent).path;
        observe(scan, effect(scan, parent), (Read){.use = i->at});
    }
    const Found found = find_path(local, i->field);
    Path *p = found.path;
    Holding *states = NULL;
    if (i->kind == DESTROY) {
        const size_t count = found.exact ? p->end - p->index : 1;
        states = NEW(flow->scratch, Holding, count);
        memset(states, 0, count * sizeof(Holding));
        flow->drops[scan->block->id] = (Drop){.at = found, .count = count, .states = states};
    }
    if (!found.exact) {
        if (states) {
            ask(scan, effect(scan, p), states);
        }
        return;
    }
    for (size_t j = p->index; j < p->end; j++) {
        Effect *state = effect(scan, flow->paths[j]);
        if (i->at && (states || (i->kind == DEINIT && j == p->index))) {
            observe(scan, state, (Read){.use = i->at});
        }
        if (states) {
            ask(scan, state, &states[j - p->index]);
        }
        state->block = scan->block;
        state->final = states || i->kind < COPY ? EMPTY : FULL;
        const Expr *at = i->kind == DEINIT || i->kind == DESTROY ? i->at : NULL;
        state->moved = (Move){.at = at, .order = scan->order++};
    }
}
// A call or a drop ends a MIR block. Along a chain with one way in and out,
// only the first read and the last change of each path reach another block.
static const bool *chain_starts(Arena *arena, const Mir *mir) {
    bool *starts = NEW(arena, bool, mir->block_count);
    memset(starts, 0, mir->block_count * sizeof(bool));
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        const Instruction *end = b->last;
        if (end->target == b->next && end->kind != SWITCH) {
            continue;
        }
        if (b->next) {
            starts[b->next->id] = true;
        }
        if (end->target) {
            starts[end->target->id] = true;
        }
        if (other_target(end)) {
            starts[other_target(end)->id] = true;
        }
        for (const SwitchCase *arm = more_cases(end); arm; arm = arm->next) {
            starts[arm->target->id] = true;
        }
    }
    return starts;
}
static void scan_block(Scan *scan) {
    for (const Instruction *i = scan->block->first; i; i = i->next) {
        for (size_t j = 0; j < input_count(i); j++) {
            use_operand(scan, i->args[j]);
        }
        if (i->kind <= DESTROY && i->dest != SIZE_MAX) {
            write_place(scan, i);
        }
    }
}
typedef struct {
    Edge *queue;
    size_t count, stamp;
    BlockState *entries;
} Work;
static void enqueue(Work *work, Edge edge) {
    BlockState *entry = &work->entries[edge.block->id];
    if (entry->visited != work->stamp) {
        entry->visited = work->stamp;
        work->queue[work->count++] = edge;
    }
}
static void successors(Work *work, Edge edge) {
    const Instruction *end = edge.block->last;
    if (end->target) {
        enqueue(work, (Edge){.block = end->target, .moved = edge.moved});
    }
    if (other_target(end)) {
        enqueue(work, (Edge){.block = other_target(end), .moved = edge.moved});
    }
    for (const SwitchCase *arm = more_cases(end); arm; arm = arm->next) {
        enqueue(work, (Edge){.block = arm->target, .moved = edge.moved});
    }
}
// The two possible states of a path each reach a block at most once.
static void propagate(Scan *scan) {
    Flow *flow = scan->flow;
    const Mir *mir = flow->function->mir;
    Work work = {.entries = NEW(flow->arena, BlockState, mir->block_count),
                 .queue = NEW(flow->arena, Edge, mir->block_count)};
    memset(work.entries, 0, mir->block_count * sizeof(BlockState));
    for (size_t index = 0; index < flow->count; ++index) {
        const size_t slot = flow->paths[index]->local->slot;
        if (!slot) {
            continue;
        }
        // Equal-length paths to the same use prefer the earlier predecessor.
        Effect *effects = NULL;
        bool needs_input = false;
        Effect *last = flow->paths[index]->effects;
        while (last) {
            Effect *previous = last->previous;
            last->previous = effects;
            effects = last;
            needs_input = needs_input || last->first.use || last->asked;
            last = previous;
        }
        flow->paths[index]->effects = effects;
        if (!needs_input) {
            continue;
        }
        for (const Effect *s = effects; s; s = s->previous) {
            work.entries[s->block->id].effect = s;
        }
        const Holding initial = slot <= flow->function->arity ? FULL : EMPTY;
        for (unsigned pass = 0; pass < 2; pass++) {
            const Holding state = pass ? FULL : EMPTY;
            work.count = 0;
            work.stamp++;
            if (initial == state) {
                enqueue(&work, (Edge){.block = mir->blocks});
            }
            for (const Effect *s = effects; s; s = s->previous) {
                if (s->final == state) {
                    successors(&work, (Edge){.block = s->block, .moved = s->moved});
                }
            }
            for (size_t j = 0; j < work.count; j++) {
                assert(work.count <= mir->block_count);
                const Edge edge = work.queue[j];
                const Effect *s = work.entries[edge.block->id].effect;
                if (s) {
                    apply(scan, &s->first, edge.moved);
                    for (const Asked *asked = s->asked; asked; asked = asked->next) {
                        *asked->state = (Holding)(*asked->state | state);
                    }
                    if (s->final) {
                        continue;
                    }
                }
                successors(&work, edge);
            }
        }
        for (const Effect *s = effects; s; s = s->previous) {
            work.entries[s->block->id].effect = NULL;
        }
    }
}
// A marked value stays open as a whole. An unmarked struct is closed when
// each must-close field has been handed on, even if other fields are live.
static bool is_open(const Drop *drop, const Path *path, Type type) {
    if (!must_close(type)) {
        return false;
    }
    const size_t first = path->index - drop->at.path->index;
    if ((type.kind == STRUCT_TYPE || type.kind == TUPLE_TYPE) && !record_of(type)->must_close) {
        for (size_t i = 0; i < record_of(type)->count; i++) {
            const Member *member = &record_of(type)->members[i];
            if (!must_close(member->type)) {
                continue;
            }
            const Path *child = inner_path(path, member);
            if (child ? is_open(drop, child, member->type) : may_hold(drop->states[first])) {
                return true;
            }
        }
        return false;
    }
    for (size_t i = 0; i < path->end - path->index; i++) {
        if (may_hold(drop->states[first + i])) {
            return true;
        }
    }
    return false;
}
static void check_closing(Scan *scan) {
    const Flow *flow = scan->flow;
    for (const BasicBlock *block = flow->function->mir->blocks; block; block = block->next) {
        const Drop *drop = &flow->drops[block->id];
        const Instruction *i = block->last;
        if (i->kind != DESTROY || !i->args[0].source.use) {
            continue;
        }
        const Type type = i->args[0].type;
        if (drop->at.exact ? !is_open(drop, drop->at.path, type)
                           : !must_close(type) || !may_drop(drop)) {
            continue;
        }
        const Expr *end = i->args[0].source.use;
        const char *name = flow->locals[i->dest]->local->name;
        const Span span = end->kind == BLOCK ? end->node->last->span : span_of(end->node);
        const char *what = name ? combine(flow->arena, "`", name, "`") : "this value";
        diagnose(scan->syntax,
                 (Problem){.span = span,
                           .text = combine(
                               flow->arena, what,
                               " is must-close, and is neither closed nor passed on here", "")});
    }
}
// Where an error of the whole function is told: a closure has no name but that of what it is in.
static Span name_span(const Function *f) {
    while (f->enclosing) {
        f = f->enclosing;
    }
    return token_of(f->node, R_NAME)->span;
}
// Tells once for a type and a function where a value of the type is too large. What a struct of no
// arguments holds is told of where the struct is, and so is a type with an error in it.
static void require_layout(Function *f, Type type) {
    if (incomplete_layout(type)) {
        f->invalid = true;
        return;
    }
    if (layout_of(type).state != TOO_LARGE) {
        return;
    }
    f->invalid = true;
    if (told_too_large(type)) {
        return;
    }
    Syntax *s = f->module->syntax;
    const Span span = name_span(f);
    const char *text = combine(s->arena, "this function uses ", type_phrase(s->arena, type),
                               ", which is too large: a value has less than 2^63 bytes");
    for (size_t i = 0; i < s->problem_count; ++i) {
        const Problem *prior = &s->problems[i];
        if (prior->span.start == span.start && prior->text && !strcmp(prior->text, text)) {
            return;
        }
    }
    diagnose(s, (Problem){.span = span, .text = text});
}
static void require_path(Function *f, const Projection *path) {
    for (; path; path = path->parent) {
        const bool steps = path->kind == INDEX_PATH || path->kind == RANGE_PATH;
        require_layout(f, steps && path->container.kind == SLICE_TYPE ? *element_of(path->container)
                                                                      : path->container);
    }
}
// What is held, what is measured, what a place_of leads through, and what a pointer steps over or a
// table tells the size of. A reference that is only passed on needs no size.
static void require_layouts(Function *f) {
    for (const Local *l = f->mir->locals; l; l = l->next) {
        require_layout(f, l->type);
    }
    for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            require_path(f, i->field);
            const size_t count = operand_count(i);
            for (size_t j = 0; j < count; ++j) {
                const Type type = i->args[j].type;
                require_path(f, i->args[j].field);
                if (i->kind == QUERY_LAYOUT) {
                    require_layout(f, type);
                } else if ((i->kind == OFFSET || i->kind == ERASE_TYPE) &&
                           (pointer(type) || reference(type))) {
                    require_layout(f, *element_of(type));
                }
            }
        }
    }
}
void prepare_frame(Function *f, Arena *arena) {
    Mir *mir = f->mir;
    mir->frame_size = 0;
    if (!mir->offsets) {
        mir->offsets = NEW(arena, size_t, mir->count + 1);
        mir->layouts = NEW(arena, Layout, mir->count);
    }
    for (const Local *l = mir->locals; l; l = l->next) {
        const Layout layout = layout_of(l->type);
        if (mir->frame_size <= INT64_MAX) {
            mir->frame_size = align_up(mir->frame_size, layout.alignment);
        }
        mir->offsets[l->slot] = mir->frame_size;
        mir->layouts[l->slot] = layout;
        if (mir->frame_size > INT64_MAX || layout.size > INT64_MAX - mir->frame_size) {
            mir->frame_size = SIZE_MAX;
        } else {
            mir->frame_size += layout.size;
        }
    }
    if (mir->frame_size <= INT64_MAX) {
        mir->frame_size = align_up(mir->frame_size, 16);
    }
    mir->offsets[mir->count] = mir->frame_size;
}
static void report_destroyed(const Function *f) {
    Syntax *s = f->module->syntax;
    for (const DestroyedMove *move = f->destroyed_moves; move; move = move->next) {
        diagnose(s, (Problem){.span = span_of(move->at),
                              .text = combine(s->arena, "`", move->owner.name,
                                              "` has a destructor, which runs on the whole value, "
                                              "so no part of it is moved out")});
    }
}
typedef enum { CHECK_BODY, CHECK_ALTERNATIVES, DROP_CHOSEN } FlowStage;
static void check_moves(Flow *flow, FlowStage stage) {
    Function *f = flow->function;
    const Mir *mir = f->mir;
    Arena *arena = flow->arena;
    const size_t before = f->module->syntax->error_count;
    if (stage != DROP_CHOSEN) {
        report_destroyed(f);
    }
    collect_paths(flow);
    const ArenaMark mark = arena_mark(arena);
    const bool *starts = chain_starts(arena, mir);
    Scan scan = {.flow = flow, .syntax = f->module->syntax};
    for (scan.block = mir->blocks; scan.block; scan.block = scan.block->next) {
        if (starts[scan.block->id]) {
            scan.first_block = scan.block->id;
        }
        scan_block(&scan);
    }
    propagate(&scan);
    arena_rewind(arena, mark);
    if (stage != DROP_CHOSEN) {
        for (const MovedUse *use = scan.missing; use; use = use->next) {
            report_move(scan.syntax, use);
        }
        if (!f->origin || f->origin->reflecting) {
            check_closing(&scan);
        }
    }
    if (scan.syntax->error_count != before) {
        f->invalid = true;
    }
}
static void check_flow(Function *f, Arena *arena, FlowStage stage) {
    const Mir *mir = f->mir;
    Arena scratch = {.memory = arena->memory};
    Flow flow = {.arena = arena, .scratch = &scratch, .function = f};
    const size_t first = f->module->syntax->problem_count;
    if (mir->has_moves) {
        check_moves(&flow, stage);
    }
    if (stage != DROP_CHOSEN) {
        check_loans(&flow);
        note_declaration(f, first);
        if (f->origin) {
            note_instance(f, first);
        }
    }
    if (stage != CHECK_ALTERNATIVES && mir->has_moves && !f->invalid) {
        elaborate_drops(&flow);
    }
    arena_clear(&scratch);
}
// What the borrows of a body are held to hangs on what each closure in it asks and ties together.
static void finalize_closures(Checked *checked, const Function *f) {
    Arena *arena = checked->program->arena;
    for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
        if (!inner->facts) {
            lower_body(checked, inner, arena);
            finalize_mir(checked, inner, arena);
        }
    }
}
void check_mir(Checked *checked, Function *f) {
    if (!f->mir || f->invalid || f->mir->is_checked || f->mir->offsets) {
        return;
    }
    Arena *arena = checked->program->arena;
    finalize_closures(checked, f);
    Mir *chosen = f->mir;
    if (chosen->all_branches) {
        // Discarded alternatives are checked with all the closures they contain.
        f->mir = chosen->all_branches;
        check_flow(f, arena, CHECK_ALTERNATIVES);
        f->mir = chosen;
        if (!f->invalid && chosen->has_moves) {
            check_flow(f, arena, DROP_CHOSEN);
        }
    } else {
        check_flow(f, arena, CHECK_BODY);
    }
    chosen->is_checked = true;
}
void finalize_mir(Checked *checked, Function *f, Arena *storage) {
    if (!f->mir || f->invalid || f->mir->offsets) {
        return;
    }
    check_mir(checked, f);
    if (f->invalid) {
        return;
    }
    if (!f->generics.count || f->origin) {
        for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
            Instruction *call = b->last;
            if (call->kind == INVOKE && call->data.call->callee->trait && !indirect_call(call)) {
                (void)lower_operator(checked, f->mir, call);
            }
        }
        expand_destructors(checked, f);
    }
    require_layouts(f);
    prepare_frame(f, storage);
}
