#include "reach.h"
#include "base/arena.h"
#include "check.h"
#include "compute.h"
#include "entry.h"
#include "finalize.h"
#include "instantiate.h"
#include "sema/check/comptime.h"
#include "sema/check/methods.h"
#include "sema/hir/hir.h"
#include "sema/mir/frame.h"
#include "sema/mir/lower.h"
#include "sema/mir/mir.h"
#include "sema/mir/table.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/circle.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/method.h"
#include "source/diagnostic.h"
#include "syntax/node.h"
#include "syntax/token.h"

enum { INSTANCE_COUNT_MAX = 262144, INSTANCE_DEPTH_MAX = 128 };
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
typedef struct Reached Reached;
struct Reached {
    Function *function;
    Reached *next;
};
// A walk of what runs: of a value, by the compiler, or of the program.
typedef struct {
    Checked *checked;
    // Reads the value whose function is the root, which the compiler runs: `NULL` in the walk of
    // the program. One may come in the middle of the other, so each has a list of its own.
    Checker *value;
    Reached *values, *last_value;
    Function *first, **tail;
    Scratch scratch;
    // Whether something that is reached cannot run, which is told.
    bool broken;
    // The program has as many instances as one may, which is told.
    bool full;
} Reach;

static void break_at(Reach *r, Function *caller) {
    r->broken = true;
    if (!r->value) {
        caller->invalid = true;
    }
}
static void note_reached(const Reach *r, Function *caller, ReachedBy reached) {
    if (!r->checked->several || r->value) {
        return;
    }
    if (!caller->reaches_tail) {
        caller->reaches_tail = &caller->reaches;
    }
    ReachedBy *kept = NEW(r->checked->program->arena, ReachedBy, 1);
    *kept = reached;
    *caller->reaches_tail = kept;
    caller->reaches_tail = &kept->next;
}

static void schedule(Reach *r, Function *f) {
    if (r->value) {
        // What a walk before this one found right is not walked again.
        if (!f->mir || f->mir->constant_ready || f->mir->preparing == r->value->function) {
            return;
        }
        f->mir->preparing = r->value->function;
        Reached *one = NEW(r->checked->program->arena, Reached, 1);
        *one = (Reached){.function = f};
        if (r->last_value) {
            r->last_value->next = one;
        } else {
            r->values = one;
        }
        r->last_value = one;
        return;
    }
    if ((!f->mir && (!f->body || f->invalid)) || f->queued || (f->generics.count && !f->origin)) {
        return;
    }
    f->queued = true;
    *r->tail = f;
    r->tail = &f->next_reached;
}

// Whether the body that a value calls is there: one is checked where it is not yet. One whose body
// is being checked is in a circle with the value.
static bool check_reached(const Reach *r, const Function *caller, Function *f,
                          const Instruction *at) {
    Function *master = f->origin ? f->origin : f;
    if (master->checking || f->checking) {
        tell_circular(caller->module->syntax, r->value->function->constant->item, at->at->node);
        return false;
    }
    if (!check_callee(r->checked, master)) {
        return false;
    }
    lower_body(r->checked, master, r->checked->program->arena);
    if (f->origin) {
        // What it lends is checked in the declaration alone.
        check_mir(r->checked, master);
    }
    if (master->invalid) {
        return false;
    }
    return !f->origin || f->mir || prepare_arguments(r->value, f->generics);
}
// Whether the instance `callee`, which `caller` calls, may be one more of the program.
static bool admit(Reach *r, Function *caller, Function *callee, const Instruction *at) {
    if (callee->origin->invalid_signature || !valid_instance_arguments(callee->generics)) {
        return false;
    }
    Arena *arena = r->checked->program->arena;
    if (oversized_list(argument_types(callee->generics))) {
        const Function *stated = at->at->kind == CALL ? at->at->value.callee : NULL;
        const char *name = stated && stated->origin ? stated->origin->name : callee->origin->name;
        refuse_instance(arena, caller, name, caller, at->at->node,
                        "` whose arguments are " OVERSIZED);
        return false;
    }
    callee->depth = caller->depth + 1;
    callee->caller = caller;
    callee->called_at = at->at->node;
    if (callee->depth > INSTANCE_DEPTH_MAX) {
        refuse_instance(arena, caller, callee->origin->name, callee, at->at->node,
                        "` deeper than the 128 instances a program may make inside one another");
        return false;
    }
    if (r->checked->instance_count == INSTANCE_COUNT_MAX) {
        // Those after the one that is past the limit are for the same cause, in the walk of any
        // other value too.
        r->full = true;
        if (!r->checked->is_full_told) {
            r->checked->is_full_told = true;
            diagnose(caller->module->syntax,
                     (Problem){.span = span_of(at->at->node),
                               .text = "this call makes an instance of a generic function past the "
                                       "262144 a program may have"});
        }
        return false;
    }
    enqueue_instance(r->checked, callee);
    return true;
}
// Whether the instance `callee` has a body, which is made where none is yet.
static bool make(Reach *r, Function *caller, Function *callee, const Instruction *at) {
    Checked *checked = r->checked;
    const bool is_new = callee->index == SIZE_MAX;
    // The program's walk lets go of a body that it is through with.
    if (callee->mir || (!is_new && !r->value)) {
        return true;
    }
    if (is_new && !admit(r, caller, callee, at)) {
        return false;
    }
    if (!r->value && checked->discard_mir && !callee->waits && !callee->trait &&
        !callee->constant && !callee->origin->reflecting && callee->origin->mir &&
        callee->origin->body) {
        callee->body = callee->origin->body;
        finish_body(checked, callee);
        return true;
    }
    const bool made = r->value ? instantiate_body(checked, callee) : instantiate(checked, callee);
    if (!made) {
        refuse_instance(checked->program->arena, caller, callee->origin->name, caller, at->at->node,
                        "` that holds a type " OVERSIZED);
    }
    return made && !(r->value && callee->invalid);
}
static void request(Reach *r, Function *caller, Function *callee, const Instruction *at) {
    if (!callee || r->full) {
        r->broken = r->broken || !callee;
        return;
    }
    note_reached(r, caller, (ReachedBy){.function = callee});
    if ((r->value && !check_reached(r, caller, callee, at)) ||
        (callee->origin && !make(r, caller, callee, at))) {
        break_at(r, caller);
        return;
    }
    if (r->value && !callee->mir && callee->trait && callee->intrinsic == NO_INTRINSIC) {
        r->broken = true;
        return;
    }
    schedule(r, callee);
}
// Whether the compiler can run `f`, by what it holds.
static bool runs_in_compiler(const Function *f) {
    if (holds_room(f->mir)) {
        const Token *name = f->enclosing ? f->node->first : token_of(f->node, R_NAME);
        diagnose(f->module->syntax,
                 (Problem){.span = name ? name->span : span_of(f->node),
                           .text = "a comptime value is computed by this function, which holds an "
                                   "`async` closure: the bytes of one are known once every "
                                   "function is checked"});
        return false;
    }
    for (const Local *l = f->mir->locals; l; l = l->next) {
        if (incomplete_layout(l->type)) {
            return false;
        }
    }
    for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind == QUERY_LAYOUT && incomplete_layout(*i->data.measured.of)) {
                return false;
            }
        }
    }
    return true;
}
static void reach_call(Reach *r, Function *caller, Instruction *at) {
    Checked *checked = r->checked;
    Invocation *call = &at->data.call;
    Function *callee = call->callee;
    if (callee && callee->trait) {
        call->method_slot = method_slot(callee);
        if (call->method_slot) {
            call->kind = CALL_METHOD;
            return;
        }
        Function **pending = checked->tail;
        callee = resolve_method(checked->program->arena, callee);
        if (!r->value) {
            pending_bodies(checked, *pending);
        }
        call->callee = callee;
        at->type = callee->result;
    }
    request(r, caller, callee, at);
}
static void reach_table(Reach *r, Function *caller, Instruction *at) {
    Checked *checked = r->checked;
    Function **pending = checked->tail;
    VTable *t = prepare_table(checked, caller, at);
    if (!r->value) {
        pending_bodies(checked, *pending);
    }
    if (!t) {
        return;
    }
    note_reached(r, caller, (ReachedBy){.table = t});
    for (size_t k = first_method(checked); k < t->count; k++) {
        request(r, caller, t->methods[k], at);
    }
}
static void reach_body(Reach *r, Function *caller, Arena *storage) {
    Checked *checked = r->checked;
    if (r->value && (caller->invalid || !runs_in_compiler(caller))) {
        r->broken = true;
        return;
    }
    Function **created = checked->tail;
    finalize_mir(checked, caller, storage);
    if (!r->value) {
        pending_bodies(checked, *created);
    }
    if (caller->invalid) {
        // It is not run, so it reaches nothing.
        r->broken = true;
        return;
    }
    for (const BasicBlock *b = caller->mir->blocks; b; b = b->next) {
        if (b->last->kind == INVOKE && b->last->data.call.kind == CALL_DIRECT) {
            reach_call(r, caller, b->last);
        }
    }
    for (const BasicBlock *b = caller->mir->blocks; b; b = b->next) {
        for (Instruction *i = b->first; i; i = i->next) {
            if (i->kind == ERASE_TYPE) {
                reach_table(r, caller, i);
            } else if (i->kind == FUNCTION_REF && r->value) {
                diagnose(caller->module->syntax,
                         (Problem){.span = span_of(i->at->node),
                                   .text = "a comptime value reaches this `extern fn`: a function "
                                           "has an address only in the program"});
                r->broken = true;
            } else if (i->kind == SHADER_REF && r->value) {
                diagnose(caller->module->syntax,
                         (Problem){.span = span_of(i->at->node),
                                   .text = "a comptime value reaches this shader, which is made "
                                           "once the whole program is checked"});
                r->broken = true;
            } else if (i->kind == FUNCTION_REF || i->kind == SHADER_REF) {
                // What is given it calls it, as the system does a callback.
                request(r, caller, i->data.function, i);
            }
        }
    }
}

bool reach_value(Checker *c) {
    Reach r = {.checked = c->checked, .value = c};
    schedule(&r, c->function);
    for (const Reached *one = r.values; one && !r.full; one = one->next) {
        reach_body(&r, one->function, c->arena);
    }
    // One of a circle is right only if all that it reaches is.
    for (const Reached *one = r.values; one; one = one->next) {
        Mir *mir = one->function->mir;
        if (mir->preparing == c->function) {
            mir->constant_ready = !r.broken;
            mir->preparing = NULL;
        }
    }
    return !r.broken;
}

static void schedule_runtime(Reach *r) {
    for (size_t i = 0; i < OF_BACKEND_COUNT; ++i) {
        const Item *item = r->checked->lang.items[of_backend[i]];
        if (item) {
            schedule(r, item->value.function);
        }
    }
}

// Every concrete body of the program is a root, and then what the backend calls: which call of the
// program is past the bound on instances does not hang on that. New closures created during
// specialization join the queue when the table that calls them becomes reachable.
void reach_program(Checked *checked) {
    for (Function *f = checked->functions; f; f = f->next) {
        if (f->origin && !f->mir) {
            instantiate(checked, f);
        }
    }
    checked->several = checked->built > 1;
    Reach r = {.checked = checked, .scratch.arena = {.memory = checked->program->arena->memory}};
    r.tail = &r.first;
    Function **next = &r.first;
    for (int is_backend = 0; is_backend < 2; ++is_backend) {
        if (is_backend) {
            // What the backend needs of the library leaves no program with one too many.
            checked->instance_count = 0;
            schedule_runtime(&r);
        }
        for (Function *f = is_backend ? NULL : checked->bodies; f; f = f->next_body) {
            // What a GPU runs is no part of what the processor does, and nothing of that calls it.
            if (is_brought(f->package) || (f->enclosing && !f->origin) || stage_of(f) == V_GPU) {
                continue;
            }
            for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
                schedule(&r, inner);
            }
            schedule(&r, f);
        }
        for (; *next && !r.full; next = &(*next)->next_reached) {
            Function *f = *next;
            if (f->mir) {
                reach_body(&r, f, checked->program->arena);
                continue;
            }
            // A check needs a concrete body through its last call and table. Keep the
            // bodies that a comptime call or the layout of a closure still needs.
            const ScratchMark mark = scratch_mark(&r.scratch);
            if (f->origin && !f->origin->reflecting) {
                f->mir = instance_mir(checked->program->arena, f, &r.scratch.arena);
                if (holds_too_large(f->mir)) {
                    f->mir = NULL;
                    f->invalid = true;
                    f->caller->invalid = true;
                    refuse_instance(checked->program->arena, f->caller, f->origin->name, f->caller,
                                    f->called_at, "` that holds a type " OVERSIZED);
                    scratch_rewind(&r.scratch, mark);
                    continue;
                }
            } else {
                lower_body(checked, f, &r.scratch.arena);
            }
            if (f->mir) {
                reach_body(&r, f, &r.scratch.arena);
                if (!f->mir->constant_ready && !holds_room(f->mir)) {
                    f->mir = NULL;
                    scratch_rewind(&r.scratch, mark);
                }
            }
        }
    }
    arena_adopt(checked->program->arena, &r.scratch.arena);
    checked->reached = r.first;
}
