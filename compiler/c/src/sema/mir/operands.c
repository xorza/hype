#include "operands.h"
#include "bounds.h"
#include "builder.h"
#include "constants.h"
#include "late_places.h"
#include "mir.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/regions.h"
#include "sema/types/type.h"
#include "syntax/node.h"
#include <assert.h>
#include <stdlib.h>

// Whether the function is a closure that captures the binding, which then has no slot here.
static bool captured(const Lowering *l, const Binding *binding) {
    return l->function->enclosing && binding->function != l->function;
}
const Binding *assigned_binding(const Expr *e) {
    while (e->kind == PROJECT || e->kind == DEREF || e->kind == INDEX || e->kind == SLICE ||
           lent_from(e)) {
        const Expr *from = lent_from(e);
        e = from ? from : e->first;
    }
    return e->kind == BINDING ? e->value.binding : NULL;
}
const Binding *place_binding(const Expr *e) {
    if (e->kind == TAKE) {
        e = e->first;
    }
    while (e->kind == PROJECT || e->kind == DEREF) {
        e = e->first;
    }
    return e->kind == BINDING ? e->value.binding : NULL;
}
Operand named_data(Lowering *l, const Expr *e) {
    const Type ref = reference_to(l->b.checked->program->arena, SHARED_REF, e->type);
    size_t slot = local(l, ref, NULL);
    emit(&l->b, (Instruction){.kind = ADDRESS,
                              .at = e,
                              .dest = slot,
                              .type = ref,
                              .args = (Operand[1]){{.type = e->type, .slot = SIZE_MAX}},
                              .data.address = {.of = e, .start = e->named->offset}});
    Operand stored = pointed_to(l->b.storage, (Operand){.type = ref, .slot = slot});
    return stored;
}
static Operand taken_operand(Lowering *l, const Expr *e) {
    l->b.mir->has_moves = true;
    const Expr *base = e->first;
    while (base->kind == PROJECT || base->kind == INDEX || base->kind == SLICE) {
        base = base->first;
    }
    Operand taken = operand(l, e->first);
    taken.moving = base->kind != GLOBAL || !copyable(base->type);
    if (taken.slot != SIZE_MAX && taken.source.use) {
        taken.source.use = e;
    }
    return taken;
}
static Operand pointee_operand(Lowering *l, const Expr *e) {
    const ExprKind kind = e->first->kind;
    const bool apart = kind == TAKE || kind == LITERAL || kind == PARAM_VALUE;
    Operand base = apart ? in_temp(l, e->first) : place_operand(l, e->first);
    base = pointed_to(l->b.storage, base);
    if (base.source.use) {
        base.source.use = e;
    }
    return base;
}
static Operand member_operand(Lowering *l, const Expr *e) {
    const Operand base = e->first->kind == TAKE ? in_temp(l, e->first) : place_operand(l, e->first);
    Operand member = project(l->b.storage, base, e->value.member);
    if (member.source.use) {
        member.source.use = e;
    }
    return member;
}
static Operand captured_operand(Lowering *l, const Expr *e) {
    const Type env = l->function->params[0].type;
    Operand base = {.slot = 1, .source.use = e, .type = env};
    if (reference(env)) {
        base = pointed_to(l->b.storage, base);
    }
    const Member *m = record_of(base.type)->members;
    while (m->capture != e->value.binding) {
        ++m;
        assert(m < record_of(base.type)->members + record_of(base.type)->count);
    }
    Operand value = project(l->b.storage, base, m);
    if (!m->captured_by_value) {
        value = pointed_to(l->b.storage, value);
    }
    value.moving = false;
    return value;
}
static Operand binding_operand(Lowering *l, const Expr *e) {
    const Binding *binding = e->value.binding;
    if (captured(l, binding)) {
        return captured_operand(l, e);
    }
    if (binding->guard_slot) {
        const Type lent = reference_to(l->b.checked->program->arena, SHARED_REF, e->type);
        return pointed_to(l->b.storage,
                          (Operand){.type = lent, .slot = binding->guard_slot, .source.use = e});
    }
    return (Operand){
        .type = e->type, .slot = binding->slot, .moving = !copyable(e->type), .source.use = e};
}
// Each form has a function of its own: expressions nest through this one, and a compiler that does
// not optimize gives every form of a function room in its frame.
static Operand named_operand(Lowering *l, const Expr *e) {
    switch (e->kind) {
    case GLOBAL:
        return copyable(e->type) ? named_data(l, e) : in_temp(l, e);
    case PARAM_VALUE:
        return (Operand){.type = e->type,
                         .slot = SIZE_MAX,
                         .kind = PARAMETER_OPERAND,
                         .source.parameter = e->value.parameter};
    case LITERAL:
        return literal_operand(l->b.checked, e);
    case TAKE:
        return taken_operand(l, e);
    case INDEX:
    case SLICE:
        return indexed(l, e);
    case DEREF:
        return pointee_operand(l, e);
    case PROJECT:
        return member_operand(l, e);
    case BINDING:
        return binding_operand(l, e);
    default:
        return in_temp(l, e);
    }
}
Operand operand(Lowering *l, const Expr *e) {
    assert(e->type.kind != UNKNOWN);
    if (late_place(e)) {
        const LatePlace late = put_off(l, e);
        return reach_place(l, &late, MUT_REF, false);
    }
    return place_operand(l, e);
}
Operand place_operand(Lowering *l, const Expr *e) {
    const Operand named = named_operand(l, e);
    const bool is_place =
        e->kind == BINDING || e->kind == PROJECT || e->kind == DEREF || e->kind == INDEX;
    if (is_place && e->type.kind == NEVER) {
        stop_after_never(l);
    }
    return named;
}
bool inert(const Expr *e) {
    if (e->kind == UNARY || e->kind == SEQUENCE_LENGTH || e->kind == BUILTIN ||
        (e->kind == CALL && is_operator(e->value.callee->intrinsic))) {
        for (const Expr *arg = e->first; arg; arg = arg->next) {
            if (!inert(arg)) {
                return false;
            }
        }
        return true;
    }
    if (e->kind == BINARY) {
        const Tag op = e->value.op;
        return op < V_ASSIGN && op != V_AND && op != V_OR && inert(e->first) &&
               inert(e->first->next);
    }
    if (e->kind == TAKE) {
        e = e->first;
    }
    while (e->kind == PROJECT || e->kind == DEREF) {
        e = e->first;
    }
    return e->kind == LITERAL || e->kind == PARAM_VALUE || e->kind == BINDING || e->kind == GLOBAL;
}
Evaluation evaluation(const Expr *first) {
    Evaluation plan = {0};
    size_t highest = 0, highest_move = 0;
    for (const Expr *e = first; e; e = e->next) {
        // Nothing is read before the first, which the link before it in a chain is: asking it at
        // each link would read the chain up to there each time.
        if (e != first && !inert(e)) {
            plan.until = e;
        }
        if (e->kind == BORROW && e->value.reserved) {
            plan.reserved = true;
            plan.late = plan.late || late_place(e->first);
        }
        if (!e->label) {
            continue;
        }
        // The aggregate uses layout order. Snapshot reads and moves that would cross.
        const size_t field = e->label->index;
        if (field < highest_move || (e->kind == TAKE && field < highest)) {
            plan.until = e;
        }
        if (field > highest) {
            highest = field;
        }
        if (e->kind == TAKE && field > highest_move) {
            highest_move = field;
        }
    }
    return plan;
}
bool behind_loan(const Lowering *l, const Expr *e) {
    bool indirect = false;
    while (e->kind == TAKE || e->kind == PROJECT || e->kind == INDEX || e->kind == SLICE ||
           e->kind == DEREF) {
        if (e->kind == DEREF) {
            indirect = true;
        }
        e = e->first;
    }
    if (e->kind == BINDING) {
        const Binding *binding = e->value.binding;
        if (captured(l, binding)) {
            return false;
        }
        const size_t slot = binding->guard_slot ? binding->guard_slot : binding->slot;
        return indirect && slot > l->parameter_count;
    }
    return indirect;
}
// Whether an argument is read through a loan or may hold one.
static bool lends(const Lowering *l, const Expr *arg) {
    return holds_reference(arg->type) || behind_loan(l, arg);
}
bool reads_loan(const Lowering *l, const Expr *e) {
    switch (e->kind) {
    case CALL:
    case CALL_FN:
        for (const Expr *arg = e->first; arg; arg = arg->next) {
            if (lends(l, arg)) {
                return true;
            }
        }
        return false;
    case BORROW: {
        // What it refers to is not read, only the reference that leads there.
        const Expr *place = e->first;
        while (place->kind == PROJECT || place->kind == INDEX || place->kind == SLICE) {
            place = place->first;
        }
        return place->kind == DEREF && behind_loan(l, place->first);
    }
    case PROJECT:
    case INDEX:
    case DEREF:
    case TAKE:
        return behind_loan(l, e);
    case UNARY:
    case BINARY:
    case BUILTIN:
    case SEQUENCE_LENGTH:
    case OWN:
    case ERASE:
    case UNSIZE:
    case UNMARK:
    case IMPLEMENTATION:
    case TO_POINTER:
        for (const Expr *part = e->first; part; part = part->next) {
            if (behind_loan(l, part)) {
                return true;
            }
        }
        return false;
    default:
        return false;
    }
}
Operand operand_apart(Lowering *l, const Expr *e) {
    const bool reads = e->kind == TAKE || (is_place(e) && e->kind != SLICE);
    return reads && behind_loan(l, e) ? in_temp(l, e) : operand(l, e);
}
Operand capture(Lowering *l, const Expr *e, Evaluation *plan) {
    assert(e);
    if (e == plan->until) {
        plan->until = NULL;
    }
    if (e == plan->aside ||
        ((e->kind == TAKE || is_place(e) || (e->kind == GLOBAL && copyable(e->type))) &&
         (plan->until || (plan->reserved && behind_loan(l, e))))) {
        return in_temp(l, e);
    }
    return operand(l, e);
}
