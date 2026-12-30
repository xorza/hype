#include "check.h"
#include "instantiate.h"
#include "sema/mir/mir.h"
#include "sema/resolve/traits.h"
#include "sema/types/dynamic.h"
#include "sema/types/frame.h"
#include "sema/types/instance.h"
#include <string.h>

enum { INSTANCE_COUNT_MAX = 262144 };
static void pending_bodies(Checked *checked, Function *first) {
    if (first) {
        check_bodies(checked, first);
        lower(checked, first);
    }
}
static bool instantiate(Checked *checked, Function *f) {
    Function **pending = checked->tail;
    const bool made = instantiate_body(checked, f);
    pending_bodies(checked, *pending);
    return made;
}
typedef struct {
    Checked *checked;
    Function *first, **tail;
    Arena scratch;
    size_t count;
    // The program has as many instances as one may, which is told.
    bool full;
} Work;

static void note_reached(const Work *work, Function *caller, ReachedBy reached) {
    if (!work->checked->several) {
        return;
    }
    if (!caller->reaches_tail) {
        caller->reaches_tail = &caller->reaches;
    }
    ReachedBy *kept = NEW(work->checked->program->arena, ReachedBy, 1);
    *kept = reached;
    *caller->reaches_tail = kept;
    caller->reaches_tail = &kept->next;
}

static void schedule(Work *work, Function *f) {
    if ((!f->mir && (!f->body || f->invalid)) || f->queued || (f->generics.count && !f->origin)) {
        return;
    }
    f->queued = true;
    *work->tail = f;
    work->tail = &f->next_reached;
}

static void request(Work *work, Function *caller, Function *callee, const Instruction *at) {
    // The one that is past the limit is told, and those after it are for the same cause.
    if (!callee || work->full) {
        return;
    }
    note_reached(work, caller, (ReachedBy){.function = callee});
    if (!callee->origin || callee->index != SIZE_MAX) {
        schedule(work, callee);
        return;
    }
    if (callee->origin->invalid_signature || !valid_instance_arguments(callee->generics)) {
        caller->invalid = true;
        return;
    }
    Checked *checked = work->checked;
    Arena *arena = checked->program->arena;
    if (oversized_list(argument_types(callee->generics))) {
        caller->invalid = true;
        const Function *stated = at->at->kind == CALL ? at->at->value.callee : NULL;
        const char *name = stated && stated->origin ? stated->origin->name : callee->origin->name;
        refuse_instance(arena, caller, name, caller, at->at->node,
                        "` whose arguments are " OVERSIZED);
        return;
    }
    callee->depth = caller->depth + 1;
    callee->caller = caller;
    callee->called_at = at->at->node;
    if (callee->depth > 128) {
        caller->invalid = true;
        refuse_instance(arena, caller, callee->origin->name, callee, at->at->node,
                        "` deeper than the 128 instances a program may make inside one another");
        return;
    }
    if (work->count == INSTANCE_COUNT_MAX) {
        caller->invalid = true;
        work->full = true;
        diagnose(caller->module->syntax,
                 (Problem){.span = span_of(at->at->node),
                           .text = "this call makes an instance of a generic function past the "
                                   "262144 a program may have"});
        return;
    }
    ++work->count;
    enqueue(checked, callee);
    if (checked->discard_mir && !callee->waits && !callee->trait && !callee->constant &&
        !callee->mir && !callee->origin->reflecting && callee->origin->mir &&
        callee->origin->body) {
        callee->body = callee->origin->body;
        finish_body(checked, callee);
    } else if (!instantiate(checked, callee)) {
        caller->invalid = true;
        refuse_instance(arena, caller, callee->origin->name, caller, at->at->node,
                        "` that holds a type " OVERSIZED);
        return;
    }
    schedule(work, callee);
}
static void reach_body(Work *work, Function *caller, Arena *storage) {
    Checked *checked = work->checked;
    Arena *arena = checked->program->arena;
    Function **created = checked->tail;
    finalize_mir(checked, caller, storage);
    pending_bodies(checked, *created);
    if (caller->invalid) {
        // It is not run, so it reaches nothing.
        return;
    }
    for (const BasicBlock *b = caller->mir->blocks; b; b = b->next) {
        if (b->last->kind != INVOKE || indirect_call(b->last)) {
            continue;
        }
        Function *callee = b->last->data.call->callee;
        if (callee && callee->trait) {
            b->last->data.call->method_slot = method_slot(callee);
            if (b->last->data.call->method_slot) {
                continue;
            }
            Function **pending = checked->tail;
            b->last->data.call->contract = callee;
            callee = resolve_method(arena, callee);
            pending_bodies(checked, *pending);
            b->last->data.call->callee = callee;
        }
        request(work, caller, callee, b->last);
    }
    for (const BasicBlock *b = caller->mir->blocks; b; b = b->next) {
        for (Instruction *i = b->first; i; i = i->next) {
            if (i->kind == FUNCTION_REF) {
                // What is given it calls it, as the system does a callback.
                request(work, caller, i->at->value.callee, i);
                continue;
            }
            if (i->kind != ERASE_TYPE) {
                continue;
            }
            Function **pending = checked->tail;
            VTable *t = prepare_table(checked, caller, i);
            pending_bodies(checked, *pending);
            if (t) {
                note_reached(work, caller, (ReachedBy){.table = t});
            }
            for (size_t k = first_method(checked); t && k < t->count; k++) {
                request(work, caller, t->methods[k], i);
            }
        }
    }
}

// Every concrete body is a root: first those of the program, so that which of its calls is past the
// bound on instances does not hang on what the backend needs of `core`. New closures created during
// specialization join the queue when the table that calls them becomes reachable.
void specialize(Checked *checked) {
    for (Function *f = checked->functions; f; f = f->next) {
        if (f->origin && !f->mir) {
            instantiate(checked, f);
        }
    }
    size_t built = 0;
    for (const Package *p = checked->program->first; p; p = p->following) {
        built += p->built;
    }
    checked->several = built > 1;
    Work work = {.checked = checked, .scratch = {.memory = checked->program->arena->memory}};
    work.tail = &work.first;
    Function **next = &work.first;
    for (int embedded = 0; embedded < 2; ++embedded) {
        for (Function *f = checked->bodies; f; f = f->next_body) {
            if (f->package->embedded != embedded || (f->enclosing && !f->origin)) {
                continue;
            }
            for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
                schedule(&work, inner);
            }
            schedule(&work, f);
        }
        for (; *next && !work.full; next = &(*next)->next_reached) {
            Function *f = *next;
            if (f->mir) {
                reach_body(&work, f, checked->program->arena);
                continue;
            }
            // A check needs a concrete body through its last call and table. Keep the
            // bodies that a comptime call or the layout of a closure still needs.
            const ArenaMark mark = arena_mark(&work.scratch);
            if (f->origin && !f->origin->reflecting) {
                f->mir = instance_mir(checked->program->arena, f, &work.scratch);
                if (holds_too_large(f->mir)) {
                    f->mir = NULL;
                    f->invalid = true;
                    f->caller->invalid = true;
                    refuse_instance(checked->program->arena, f->caller, f->origin->name, f->caller,
                                    f->called_at, "` that holds a type " OVERSIZED);
                    arena_rewind(&work.scratch, mark);
                    continue;
                }
            } else {
                lower_body(checked, f, &work.scratch);
            }
            if (f->mir) {
                reach_body(&work, f, &work.scratch);
                if (!f->mir->constant_ready && !holds_room(f->mir)) {
                    f->mir = NULL;
                    arena_rewind(&work.scratch, mark);
                }
            }
        }
    }
    arena_adopt(checked->program->arena, &work.scratch);
    checked->reached = work.first;
}
