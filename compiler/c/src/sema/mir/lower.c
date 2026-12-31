#include "lower.h"
#include "arms.h"
#include "base/arena.h"
#include "bounds.h"
#include "builder.h"
#include "constants.h"
#include "late_places.h"
#include "mir.h"
#include "primitives.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/notes.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/regions.h"
#include "sema/types/type.h"
#include "syntax/node.h"
#include <assert.h>
#include <stdlib.h>

void emit_value(Lowering *l, Instruction value) {
    if (value.dest == SIZE_MAX) {
        value.dest = local(l, written_type(&value), NULL);
    }
    emit(&l->b, value);
}
static void dead_block(Lowering *l) {
    l->may_skip = true;
    place(&l->b, fresh(&l->b));
}
void stop_after_never(Lowering *l) {
    jump(&l->b, l->b.block);
    dead_block(l);
}
void cleanup(Lowering *l, const Local *storage, const Expr *defer) {
    Cleanup *action = NEW(&l->scratch, Cleanup, 1);
    *action = (Cleanup){.storage = storage, .deferred = defer, .outer = l->cleanup};
    l->cleanup = action;
}
size_t local(Lowering *l, Type type, const char *name) {
    assert(type.kind != UNKNOWN);
    const size_t slot = add_local(l->b.storage, l->b.mir, type, name);
    emit(&l->b, (Instruction){.kind = LIVE, .dest = slot});
    cleanup(l, l->b.mir->last, NULL);
    return slot;
}
void destroy(Lowering *l, Operand target, const Expr *end) {
    l->b.mir->has_moves = true;
    BasicBlock *next = fresh(&l->b);
    emit(&l->b, (Instruction){.kind = DESTROY,
                              .type = target.type,
                              .dest = target.slot,
                              .field = target.field,
                              .target = next,
                              .at = target.source.use,
                              .data.end = end});
    place(&l->b, next);
}
static void end_local(Lowering *l, const Local *local, const Expr *end) {
    if (needs_drop(local->type)) {
        destroy(l, (Operand){.slot = local->slot, .type = local->type}, end);
    }
    if (local->slot > l->parameter_count) {
        emit(&l->b, (Instruction){.kind = DEAD, .dest = local->slot, .at = end});
    }
}
void unwind(Lowering *l, Cleanup *mark, const Expr *end) {
    while (l->cleanup != mark) {
        Cleanup *action = l->cleanup;
        if (!action) {
            abort();
        }
        l->cleanup = action->outer;
        if (action->deferred) {
            into(l, action->deferred, SIZE_MAX);
            unwind(l, action->outer, action->deferred);
        } else {
            end_local(l, action->storage, end);
        }
    }
    l->cleanup = mark;
}
Operand in_temp(Lowering *l, const Expr *e) {
    const size_t slot = local(l, e->type, NULL);
    into(l, e, slot);
    return (Operand){.type = e->type, .slot = slot, .moving = !copyable(e->type)};
}
// Whether the function is a closure that captures the binding, which then has no slot here.
static bool captured(const Lowering *l, const Binding *binding) {
    return l->function->enclosing && binding->function != l->function;
}
// What the place `e` is in, by whatever leads there.
static const Binding *assigned_binding(const Expr *e) {
    while (e->kind == PROJECT || e->kind == DEREF || e->kind == INDEX || e->kind == SLICE ||
           lent_from(e)) {
        const Expr *from = lent_from(e);
        e = from ? from : e->first;
    }
    return e->kind == BINDING ? e->value.binding : NULL;
}
// What the place `e` is in, where no index leads there.
static const Binding *place_binding(const Expr *e) {
    if (e->kind == TAKE) {
        e = e->first;
    }
    while (e->kind == PROJECT || e->kind == DEREF) {
        e = e->first;
    }
    return e->kind == BINDING ? e->value.binding : NULL;
}
static Operand named_data(Lowering *l, const Expr *e) {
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
// Whether evaluating the expression writes to no place.
bool inert(const Expr *e) {
    if (e->kind == UNARY || e->kind == SEQUENCE_LENGTH || e->kind == BUILTIN) {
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
typedef struct {
    // The last that is not inert: what is read before it is copied.
    const Expr *until;
    // One that is given away where nothing of what is emitted for the call would tell of it.
    const Expr *aside;
    // Whether one is lent in two phases, and of a place that is put off.
    bool reserved, late;
} Evaluation;
static Evaluation evaluation(const Expr *first) {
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
static bool behind_loan(const Lowering *l, const Expr *e) {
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
// Whether what writes the value reads through a loan made in this body, which may be of the place
// the value is written to.
static bool reads_loan(const Lowering *l, const Expr *e) {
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
// An operand that reads through no loan, so the place that is written may be the one lent.
static Operand operand_apart(Lowering *l, const Expr *e) {
    const bool reads = e->kind == TAKE || (is_place(e) && e->kind != SLICE);
    return reads && behind_loan(l, e) ? in_temp(l, e) : operand(l, e);
}
// Whether one of the arguments is lent of a place that is put off, in the binding that `read` is in
// too.
static bool lent_late(const Expr *args, const Expr *read) {
    const Binding *of = assigned_binding(read->kind == TAKE ? read->first : read);
    for (const Expr *arg = args; arg; arg = arg->next) {
        if (arg->kind == BORROW && arg->value.reserved && late_place(arg->first) &&
            (!of || of == assigned_binding(arg->first))) {
            return true;
        }
    }
    return false;
}
static Operand capture(Lowering *l, const Expr *e, Evaluation *plan) {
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

// Whether the first argument is evaluated to a local of its own, as what the call is lowered to
// does not tell what becomes of it.
static bool holds_first(Intrinsic op, const Expr *arg) {
    switch (op) {
    // The type alone may answer, and a value with nothing to destroy ends as it is.
    case VALUE_SIZE:
    case VALUE_ALIGN:
    case PTR_DROP:
        return true;
    // A place behind it is read or written, which gives nothing away.
    case PTR_READ:
    case PTR_WRITE:
        return arg->kind == TAKE;
    case SEQ_LEN:
    case SLICE_PTR:
    case SLICE_MUT_PTR:
    case STR_BYTES:
    case STR_FROM_BYTES:
        return arg->kind == TAKE || arg->kind == LITERAL || arg->kind == PARAM_VALUE;
    default:
        return false;
    }
}
Operand *call_arguments(Lowering *l, const Expr *arg, size_t arity, Intrinsic op) {
    Evaluation plan = evaluation(arg);
    if (arity && holds_first(op, arg)) {
        plan.aside = arg;
    }
    Operand *args = NEW(l->b.storage, Operand, arity);
    LatePlace *late = plan.late ? NEW(l->b.storage, LatePlace, arity) : NULL;
    const Expr *value = arg;
    for (size_t i = 0; i < arity; i++, value = value->next) {
        if (!late) {
            args[i] = capture(l, value, &plan);
        } else if (value->kind == BORROW && value->value.reserved && late_place(value->first)) {
            late[i] = put_off(l, value->first);
        } else {
            const bool reads = value->kind == TAKE || is_place(value);
            args[i] = reads && lent_late(arg, value) ? in_temp(l, value) : capture(l, value, &plan);
        }
    }
    // What is lent of a place that is put off is lent once all of them are evaluated.
    value = arg;
    for (size_t i = 0; late && i < arity; i++, value = value->next) {
        if (value->kind == BORROW && value->value.reserved && late_place(value->first)) {
            args[i] = lend_place(l, value, value->type, reach_place(l, &late[i], MUT_REF, true));
        }
    }
    return args;
}

static bool binds(const Expr *test) {
    return test->kind == IS || (test->kind == BINARY && test->value.op == V_AND &&
                                (binds(test->first) || binds(test->first->next)));
}
void conditional(Lowering *l, const Expr *test, BasicBlock *no, Cleanup *outer) {
    if (test->kind == IS) {
        lower_is(l, test, no, outer);
        return;
    }
    if (test->kind == BINARY && test->value.op == V_AND) {
        conditional(l, test->first, no, outer);
        conditional(l, test->first->next, no, outer);
        return;
    }
    Cleanup *mark = l->cleanup;
    const Operand value = operand(l, test);
    BasicBlock *yes = fresh(&l->b);
    Cleanup *temps = l->cleanup;
    BasicBlock *clean = temps != outer ? fresh(&l->b) : no;
    branch(&l->b, value, 0, clean, yes);
    if (clean != no) {
        place(&l->b, clean);
        unwind(l, outer, test);
        jump(&l->b, no);
    }
    place(&l->b, yes);
    l->cleanup = temps;
    unwind(l, mark, test);
}

static void lower_if(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *test = expr->first, *then = test->next, *otherwise = then->next;
    BasicBlock *no = fresh(&l->b);
    Cleanup *mark = l->cleanup;
    conditional(l, test, no, mark);
    into(l, then, otherwise ? dest : SIZE_MAX);
    unwind(l, mark, expr);
    BasicBlock *join = otherwise ? fresh(&l->b) : no;
    jump(&l->b, join);
    l->cleanup = mark;
    place(&l->b, no);
    if (otherwise) {
        into(l, otherwise, dest);
        unwind(l, mark, expr);
        jump(&l->b, join);
        place(&l->b, join);
        l->cleanup = mark;
    }
}
static void loop_body(Lowering *l, const Expr *expr) {
    LoopTargets *outer = l->loop;
    LoopTargets loop = {.head = fresh(&l->b), .exit = fresh(&l->b), .mark = l->cleanup};
    jump(&l->b, loop.head);
    place(&l->b, loop.head);
    const Expr *body = expr->first;
    if (expr->kind == WHILE) {
        conditional(l, body, loop.exit, loop.mark);
        body = body->next;
    }
    l->loop = &loop;
    into(l, body, SIZE_MAX);
    unwind(l, loop.mark, expr);
    jump(&l->b, loop.head);
    l->loop = outer;
    l->cleanup = loop.mark;
    l->may_skip = l->may_skip || expr->type.kind == NEVER;
    place(&l->b, loop.exit);
}
// What an assignment writes, a value or that of the operator `op` on `left` and `right`.
static void assign_late(Lowering *l, const Expr *expr) {
    const Expr *lhs = expr->first, *rhs = lhs->next;
    const LatePlace late = put_off(l, lhs);
    Instruction write = {.kind = COPY, .at = expr};
    Operand *args = NEW(l->b.storage, Operand, 2);
    write.args = args;
    Operand target = {0};
    if (expr->value.op == V_ASSIGN) {
        // What is read where it is lies apart from what the place is lent from, so the loan is made
        // first.
        const Binding *source = place_binding(rhs);
        const bool there = rhs->kind == LITERAL || rhs->kind == PARAM_VALUE ||
                           (source && source != assigned_binding(lhs) && !behind_loan(l, rhs));
        if (!there) {
            args[0] = in_temp(l, rhs);
        }
        target = reach_place(l, &late, MUT_REF, !inert(rhs));
        if (needs_drop(lhs->type)) {
            destroy(l, target, expr);
        }
        if (there) {
            args[0] = operand(l, rhs);
        }
    } else {
        write.kind = CALCULATE;
        write.data.op = assignment_op(expr->value.op);
        // Where the value uses what the place is lent from, a `&` leaves it that: so the place is
        // reached by one to be read, and once more to be written.
        const bool twice = late.repeatable && used_in(l, late.from, rhs);
        target = reach_place(l, &late, twice ? SHARED_REF : MUT_REF, false);
        args[0] = target;
        if (twice || !inert(rhs)) {
            args[0] = (Operand){.type = target.type, .slot = local(l, target.type, NULL)};
            emit(&l->b,
                 (Instruction){.kind = COPY, .dest = args[0].slot, .args = (Operand[1]){target}});
        }
        args[1] = twice ? in_temp(l, rhs) : operand_apart(l, rhs);
        if (twice) {
            target = reach_place(l, &late, MUT_REF, !inert(rhs));
        } else if (!inert(rhs)) {
            recheck(l, target, expr);
        }
    }
    write.dest = target.slot;
    write.field = target.field;
    emit(&l->b, write);
}
static void binary(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *lhs = expr->first, *rhs = lhs->next;
    Tag op = expr->value.op;
    if (op == V_AND || op == V_OR) {
        if (dest == SIZE_MAX) {
            dest = local(l, expr->type, NULL);
        }
        Cleanup *mark = l->cleanup;
        // The left of an `&&` tests no pattern either, which `into` would look for at each link of
        // a chain.
        if (op == V_AND && lhs->kind == BINARY && lhs->value.op == V_AND) {
            binary(l, lhs, dest);
        } else {
            into(l, lhs, dest);
        }
        unwind(l, mark, lhs);
        BasicBlock *right = fresh(&l->b), *end = fresh(&l->b);
        branch(&l->b, (Operand){.type = expr->type, .slot = dest}, 0, op == V_AND ? end : right,
               op == V_AND ? right : end);
        place(&l->b, right);
        into(l, rhs, dest);
        unwind(l, mark, rhs);
        jump(&l->b, end);
        place(&l->b, end);
        return;
    }
    const Projection *field = NULL;
    Operand a = {.slot = SIZE_MAX};
    if (op >= V_ASSIGN && late_place(lhs)) {
        assign_late(l, expr);
        return;
    }
    if (op >= V_ASSIGN) {
        const Operand target = place_operand(l, lhs);
        dest = target.slot;
        field = target.field;
        if (op == V_ASSIGN) {
            const bool single =
                rhs->kind == LITERAL || rhs->kind == PARAM_VALUE || rhs->kind == GLOBAL ||
                rhs->kind == CALL || rhs->kind == CALL_FN || rhs->kind == TAKE ||
                rhs->kind == OWN || rhs->kind == INDEX || rhs->kind == SEQUENCE_LENGTH ||
                rhs->kind == ERASE || rhs->kind == UNSIZE || rhs->kind == UNMARK ||
                rhs->kind == IMPLEMENTATION || rhs->kind == TO_POINTER || rhs->kind == BINDING ||
                rhs->kind == PROJECT || rhs->kind == DEREF || rhs->kind == BORROW ||
                rhs->kind == UNARY || rhs->kind == BUILTIN ||
                (rhs->kind == BINARY && rhs->value.op != V_AND && rhs->value.op != V_OR);
            // A `()` is written by nothing but a call.
            const bool written =
                rhs->type.kind != UNIT || rhs->kind == CALL || rhs->kind == CALL_FN;
            if (!field && !needs_drop(lhs->type) && single && written && !reads_loan(l, rhs)) {
                into(l, rhs, dest);
                return;
            }
            const Binding *source = place_binding(rhs);
            const bool drop = needs_drop(lhs->type);
            const bool aside =
                drop && (!source || source == assigned_binding(lhs) || behind_loan(l, rhs));
            const bool first = aside || !inert(rhs);
            const Operand old = {.slot = dest, .field = field, .type = lhs->type};
            Operand value = {.slot = SIZE_MAX};
            if (first) {
                value = aside ? in_temp(l, rhs) : operand_apart(l, rhs);
                recheck(l, target, expr);
                if (drop) {
                    destroy(l, old, expr);
                }
            } else {
                if (drop) {
                    destroy(l, old, expr);
                }
                value = operand_apart(l, rhs);
            }
            emit_value(l, (Instruction){.kind = COPY,
                                        .args = (Operand[1]){value},
                                        .dest = dest,
                                        .field = field,
                                        .at = expr});
            return;
        }
        op = assignment_op(op);
        a = target;
        if (!inert(rhs)) {
            const size_t slot = local(l, a.type, NULL);
            emit(&l->b, (Instruction){.kind = COPY, .dest = slot, .args = (Operand[1]){a}});
            a = (Operand){.type = a.type, .slot = slot};
        }
    } else {
        Evaluation plan = evaluation(lhs);
        a = capture(l, lhs, &plan);
    }
    const Operand other = expr->value.op >= V_ASSIGN ? operand_apart(l, rhs) : operand(l, rhs);
    if (field && !inert(rhs)) {
        recheck(l, (Operand){.slot = dest, .field = field}, expr);
    }
    emit_value(l, (Instruction){.kind = CALCULATE,
                                .at = expr,
                                .args = (Operand[2]){a, other},
                                .dest = dest,
                                .field = field,
                                .data.op = op});
}

static void bind_storage(Lowering *l, const Expr *shape, Cleanup *oldest_defer) {
    if (shape->kind != BOUND && shape->kind != LET) {
        for (const Expr *item = shape->first; item; item = item->next) {
            bind_storage(l, item, oldest_defer);
            if (shape->kind == ALTERNATIVE) {
                break;
            }
        }
        return;
    }
    Binding *binding = shape->value.binding;
    binding->slot = local(l, binding->type, binding->name);
    // All locals outlive every deferred call in their own block.
    if (oldest_defer) {
        Cleanup *storage = l->cleanup;
        l->cleanup = storage->outer;
        storage->outer = oldest_defer->outer;
        oldest_defer->outer = storage;
    }
}
static void chosen_value(Lowering *l, const Expr *e, size_t dest) {
    Cleanup *mark = l->cleanup;
    into(l, e, dest);
    unwind(l, mark, e);
}
static void lower_choice(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *first = expr->first;
    assert(first);
    if (l->branches == ONE_BRANCH || !first->next) {
        for (size_t i = 0; i < expr->value.chosen; i++) {
            assert(first->next);
            first = first->next;
        }
        chosen_value(l, first, dest);
        return;
    }
    l->saw_choice = true;
    size_t count = 0;
    for (const Expr *e = first->next; e; e = e->next) {
        ++count;
    }
    BasicBlock *start = fresh(&l->b);
    SwitchCase *cases = NEW(&l->scratch, SwitchCase, count);
    for (size_t i = 0; i < count; ++i) {
        cases[i] = (SwitchCase){.value = i + 1, .target = fresh(&l->b)};
    }
    const Operand chosen = {
        .type = primitive("usize"), .slot = SIZE_MAX, .value = expr->value.chosen};
    emit_switch(&l->b, chosen, cases, count, start);
    BasicBlock *join = fresh(&l->b);
    const Expr *value = first;
    for (size_t i = 0; i <= count; ++i, value = value->next) {
        place(&l->b, i ? cases[i - 1].target : start);
        chosen_value(l, value, dest);
        jump(&l->b, join);
    }
    place(&l->b, join);
}
static void unsize_box(Lowering *l, const Expr *expr, size_t dest) {
    const Operand source = operand(l, expr->first);
    const Operand whole = {.slot = local(l, source.type, NULL), .type = source.type};
    emit(&l->b,
         (Instruction){.kind = COPY, .at = expr, .dest = whole.slot, .args = (Operand[1]){source}});
    const Member *from = record_of(whole.type)->members;
    const Member *to = record_of(expr->type)->members;
    Operand *args = NEW(l->b.storage, Operand, 2);
    args[0] = (Operand){.type = to[0].type, .slot = local(l, to[0].type, NULL)};
    Operand pointer_value = project(l->b.storage, whole, &from[0]);
    pointer_value.moving = false;
    emit(&l->b, (Instruction){.kind = expr->kind == ERASE ? ERASE_TYPE : TO_SLICE,
                              .at = expr,
                              .type = to[0].type,
                              .args = (Operand[1]){pointer_value},
                              .dest = args[0].slot});
    args[1] = (Operand){.type = to[1].type, .slot = local(l, to[1].type, NULL), .moving = true};
    Operand alloc = project(l->b.storage, whole, &from[1]);
    alloc.moving = false;
    emit(&l->b, (Instruction){
                    .kind = COPY, .at = expr, .args = (Operand[1]){alloc}, .dest = args[1].slot});
    emit(&l->b, (Instruction){.kind = DEINIT, .dest = whole.slot, .at = expr});
    emit_value(l, (Instruction){.kind = ASSEMBLE,
                                .at = expr,
                                .type = expr->type,
                                .args = args,
                                .arg_count = 2,
                                .dest = dest});
}
// Writes the `()` of an expression that gives it by no instruction of its own, so that a local has
// its value on each way to where it is read. The result is read by nothing in the body.
static void write_unit(Lowering *l, const Expr *expr, size_t dest) {
    if (dest && dest != SIZE_MAX && expr->type.kind == UNIT) {
        emit_value(l, (Instruction){.kind = COPY,
                                    .dest = dest,
                                    .args = (Operand[1]){{.type = expr->type, .slot = SIZE_MAX}},
                                    .at = expr});
    }
}
static void lower_block(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    Cleanup *outer = l->cleanup;
    Cleanup *oldest_defer = NULL;
    bool has_tail = false;
    for (const Expr *stmt = arg; stmt; stmt = stmt->next) {
        has_tail = !expr->value.statements_only && stmt->kind != LET && stmt->kind != UNPACK &&
                   stmt->kind != DEFER;
        if (stmt->kind == DEFER) {
            cleanup(l, NULL, stmt->first);
            if (!oldest_defer) {
                oldest_defer = l->cleanup;
            }
            continue;
        }
        Cleanup *mark = l->cleanup;
        if (stmt->kind == LET || stmt->kind == UNPACK) {
            bind_storage(l, stmt->kind == LET ? stmt : stmt->first, oldest_defer);
            mark = l->cleanup;
            if (stmt->kind == LET) {
                into(l, stmt->first, stmt->value.binding->slot);
            } else {
                unpack(l, stmt);
            }
        } else {
            into(l, stmt, stmt->next || expr->value.statements_only ? SIZE_MAX : dest);
        }
        unwind(l, mark, stmt);
    }
    unwind(l, outer, expr);
    if (!has_tail) {
        write_unit(l, expr, dest);
    }
}

// The value ends here, and what it was made with ends with the statement.
static void lower_drop(Lowering *l, const Expr *expr) {
    const Expr *value = expr->first;
    if (!needs_drop(value->type)) {
        into(l, value, SIZE_MAX);
        return;
    }
    const size_t slot = local(l, value->type, NULL);
    Cleanup *held = l->cleanup;
    into(l, value, slot);
    end_local(l, held->storage, expr);
    Cleanup **at = &l->cleanup;
    while (*at != held) {
        at = &(*at)->outer;
    }
    *at = held->outer;
}

static void lower_call(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    const Function *callee = expr->value.callee;
    if (callee->intrinsic == ASSERT_TRUE && lower_comparison_assertion(l, expr)) {
        write_unit(l, expr, dest);
        return;
    }
    const bool indirect = expr->kind == CALL_FN;
    size_t arity = callee->arity + (indirect ? 1U : 0U);
    if (!indirect && variadic_function(callee)) {
        arity = 0;
        for (const Expr *item = arg; item; item = item->next) {
            ++arity;
        }
    }
    Operand *args = call_arguments(l, arg, arity, callee->intrinsic);
    if (callee->intrinsic != NO_INTRINSIC && lower_primitive(l, expr, dest, args)) {
        const Intrinsic op = callee->intrinsic;
        if (op == ASSERT_TRUE || op == FORGET || op == PTR_DROP || op == PTR_WRITE) {
            write_unit(l, expr, dest);
        }
        return;
    }
    call_item(l, expr, expr->value.callee, args, arity, dest);
}
void call_item(Lowering *l, const Expr *call, Function *callee, Operand *args, size_t arity,
               size_t dest) {
    const bool value = call->kind == CALL_FN;
    const CallKind kind = !value                                      ? CALL_DIRECT
                          : call->first->type.kind == EXTERN_FUNCTION ? CALL_ADDRESS
                                                                      : CALL_VALUE;
    // What a `with` put in force was held to answer there.
    const Expr *of = call->first;
    const bool is_answered = of && of->kind == BINDING && of->value.binding->effect;
    BasicBlock *next = fresh(&l->b);
    emit_value(l,
               (Instruction){.kind = INVOKE,
                             .dest = dest,
                             .args = args,
                             .target = next,
                             .at = call,
                             .arg_count = arity,
                             .data.call = {.kind = kind,
                                           .is_answered = is_answered,
                                           .callee = callee,
                                           .method_slot = kind == CALL_VALUE ? TABLE_METHODS : 0}});
    place(&l->b, next);
    if (call->type.kind == NEVER) {
        stop_after_never(l);
    }
}

static void lower_builtin(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    Operand inputs[3] = {{.slot = SIZE_MAX}, {.slot = SIZE_MAX}, {.slot = SIZE_MAX}};
    Instruction op = {
        .kind = INTRINSIC,
        .at = expr,
        .type = expr->type,
        .dest = dest,
        .args = inputs,
        .data.builtin = {.op = expr->value.operation.op, .target = expr->value.operation.target}};
    Evaluation plan = evaluation(arg);
    inputs[0] = capture(l, arg, &plan);
    if (arg->next) {
        inputs[1] = capture(l, arg->next, &plan);
        if (arg->next->next) {
            inputs[2] = operand(l, arg->next->next);
        }
    }
    emit_value(l, op);
}

static void lower_unary(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    const Operand value = operand(l, arg);
    emit_value(l, (Instruction){.kind = CALCULATE,
                                .at = expr,
                                .data.op = expr->value.op,
                                .args = (Operand[1]){value},
                                .dest = dest});
}

static void lower_length(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    const Operand of = operand(l, arg);
    emit_value(l,
               (Instruction){.kind = LENGTH, .at = expr, .dest = dest, .args = (Operand[1]){of}});
}

// An operator, or a test, which may bind names.
static void lower_test(Lowering *l, const Expr *expr, size_t dest) {
    if (!binds(expr)) {
        binary(l, expr, dest);
        if (expr->kind == BINARY && expr->value.op >= V_ASSIGN) {
            write_unit(l, expr, dest);
        }
        return;
    }
    if (dest == SIZE_MAX) {
        dest = local(l, expr->type, NULL);
    }
    Cleanup *mark = l->cleanup;
    BasicBlock *no = fresh(&l->b), *join = fresh(&l->b);
    conditional(l, expr, no, mark);
    unwind(l, mark, expr);
    emit_value(
        l, (Instruction){.kind = COPY,
                         .dest = dest,
                         .args = (Operand[1]){{.type = expr->type, .slot = SIZE_MAX, .value = 1}}});
    jump(&l->b, join);
    place(&l->b, no);
    emit_value(l, (Instruction){.kind = COPY,
                                .dest = dest,
                                .args = (Operand[1]){{.type = expr->type, .slot = SIZE_MAX}}});
    jump(&l->b, join);
    place(&l->b, join);
}

// A value that is of another type as it stands.
static void lower_cast(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    if ((expr->kind == ERASE || expr->kind == UNSIZE) && record_if_any(expr->type)) {
        unsize_box(l, expr, dest);
        return;
    }
    Operand source = {0};
    if (expr->kind == OWN && arg->kind == CLOSURE && promotable(arg)) {
        const Type ref = reference_to(l->b.checked->program->arena, MUT_REF, arg->type);
        const size_t ptr = local(l, ref, NULL);
        emit(&l->b, (Instruction){
                        .kind = ADDRESS,
                        .at = arg,
                        .type = reference_to(l->b.checked->program->arena, SHARED_REF, arg->type),
                        .dest = ptr,
                        .args = (Operand[1]){{.type = arg->type, .slot = SIZE_MAX}},
                        .data.address = {.of = arg, .start = promote(l->b.checked, arg)}});
        source = pointed_to(l->b.storage, (Operand){.slot = ptr, .type = ref});
    } else if (expr->kind == OWN && arg->kind == TAKE) {
        source = in_temp(l, arg);
    } else {
        source = operand(l, arg);
    }
    Instruction cast = {.at = expr, .type = expr->type, .dest = dest, .args = (Operand[1]){source}};
    if (expr->kind == ERASE || expr->kind == OWN) {
        cast.kind = ERASE_TYPE;
        cast.data.erased.owned = expr->kind == OWN ? arg : NULL;
    } else if (expr->kind == UNMARK) {
        cast.kind = COPY;
    } else if (expr->kind == UNSIZE) {
        cast.kind = TO_SLICE;
    } else {
        cast.kind = CAST;
        cast.data.cast = expr->kind == TO_POINTER ? CAST_TO_POINTER : CAST_SAME_BYTES;
    }
    emit_value(l, cast);
}

static void lower_parts(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    Evaluation plan = evaluation(arg);
    const size_t count = field_count(expr);
    Operand *args = NEW(l->b.storage, Operand, count);
    size_t index = 0;
    for (const Expr *item = arg; item; item = item->next) {
        args[item->label ? item->label->index - field_start(expr) : index++] =
            capture(l, item, &plan);
    }
    emit_value(l,
               (Instruction){.kind = ASSEMBLE,
                             .at = expr,
                             .type = expr->type,
                             .args = args,
                             .arg_count = count,
                             .dest = dest,
                             .data.variant = expr->kind == VARIANT ? expr->value.variant : NULL});
}

// Lends `of`, which `borrow` does as the source has it, as `type`: a `&mut` may be lent as a `&`.
static void lend_to(Lowering *l, const Expr *borrow, Type type, Operand of, size_t dest) {
    of.moving = false;
    const bool is_reserved = type.kind == MUT_REF && borrow->value.reserved;
    emit_value(l, (Instruction){.kind = ADDRESS,
                                .at = borrow,
                                .type = type,
                                .dest = dest,
                                .args = (Operand[1]){of},
                                .data.address = {.of = borrow->first, .is_reserved = is_reserved}});
}
static void lower_borrow(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    if ((arg->kind == CLOSURE || (expr->type.kind == SHARED_REF && copyable(arg->type))) &&
        promotable(arg)) {
        emit_value(l,
                   (Instruction){.kind = ADDRESS,
                                 .at = expr,
                                 .type = expr->type,
                                 .dest = dest,
                                 .args = (Operand[1]){{.type = arg->type, .slot = SIZE_MAX}},
                                 .data.address = {.of = arg, .start = promote(l->b.checked, arg)}});
        return;
    }
    Operand of = arg->kind == GLOBAL || arg->kind == BINDING || arg->kind == PROJECT ||
                         arg->kind == DEREF || arg->kind == INDEX || arg->kind == SLICE
                     ? operand(l, arg)
                     : in_temp(l, arg);
    lend_to(l, expr, expr->type, of, dest);
}
Operand lend_place(Lowering *l, const Expr *borrow, Type type, Operand of) {
    const size_t slot = local(l, type, NULL);
    lend_to(l, borrow, type, of, slot);
    return (Operand){.type = type, .slot = slot, .moving = !copyable(type)};
}
void into(Lowering *l, const Expr *expr, size_t dest) {
    // What is wrong was told of, and its body is not lowered.
    assert(expr->type.kind != UNKNOWN);
    const Expr *arg = expr->first;
    switch (expr->kind) {
    case CHOSEN:
        lower_choice(l, expr, dest);
        break;
    case BLOCK:
        lower_block(l, expr, dest);
        break;
    case FUNCTION_ADDRESS:
        emit_value(l, (Instruction){.kind = FUNCTION_REF,
                                    .at = expr,
                                    .type = expr->type,
                                    .dest = dest,
                                    .data.function = expr->value.callee});
        break;
    case CALL_FN:
    case CALL:
        lower_call(l, expr, dest);
        break;
    case BUILTIN:
        lower_builtin(l, expr, dest);
        break;
    case UNARY:
        lower_unary(l, expr, dest);
        break;
    case SEQUENCE_LENGTH:
        lower_length(l, expr, dest);
        break;
    case MATCH:
        lower_match(l, expr, dest);
        break;
    case IS:
    case BINARY:
        lower_test(l, expr, dest);
        break;
    case IMPLEMENTATION:
    case UNMARK:
    case ERASE:
    case OWN:
    case TO_POINTER:
    case UNSIZE:
        lower_cast(l, expr, dest);
        break;
    case CLOSURE:
    case ARRAY:
    case VARIANT:
    case STRUCT:
    case TUPLE:
        lower_parts(l, expr, dest);
        break;
    case BORROW:
        lower_borrow(l, expr, dest);
        break;
    case INDEX:
    case SLICE:
    case DEREF:
    case PROJECT:
    case LITERAL:
    case PARAM_VALUE:
    case GLOBAL:
    case TAKE:
    case BINDING:
        if (expr->kind == LITERAL && expr->type.kind == UNIT) {
            write_unit(l, expr, dest);
            break;
        }
        if (dest == SIZE_MAX &&
            (expr->kind == LITERAL || expr->kind == PARAM_VALUE || expr->kind == GLOBAL)) {
            break;
        }
        {
            const Operand value = expr->kind == GLOBAL ? named_data(l, expr) : operand(l, expr);
            emit_value(l, (Instruction){
                              .kind = COPY, .dest = dest, .args = (Operand[1]){value}, .at = expr});
        }
        break;
    case DROP:
        lower_drop(l, expr);
        write_unit(l, expr, dest);
        break;
    case IF:
        lower_if(l, expr, dest);
        if (!arg->next->next) {
            write_unit(l, expr, dest);
        }
        break;
    case LOOP:
    case WHILE:
        loop_body(l, expr);
        write_unit(l, expr, dest);
        break;
    case BREAK:
    case CONTINUE: {
        LoopTargets *loop = l->loop;
        if (!loop) {
            abort();
        }
        Cleanup *saved = l->cleanup;
        unwind(l, loop->mark, expr);
        jump(&l->b, expr->kind == BREAK ? loop->exit : loop->head);
        l->cleanup = saved;
        dead_block(l);
        break;
    }
    case RETURN: {
        if (arg) {
            into(l, arg, 0);
        }
        Cleanup *saved = l->cleanup;
        unwind(l, NULL, expr);
        emit(&l->b, (Instruction){.kind = RET, .at = expr});
        l->cleanup = saved;
        dead_block(l);
        break;
    }
    case LET:
    case UNPACK:
    case WILD:
    case BOUND:
    case ALTERNATIVE:
    case ARM:
    case DEFER:
        abort();
    }
}

void lower(Checked *checked, Function *first) {
    for (Function *f = first; f; f = f->next) {
        if (!f->origin && (!checked->discard_mir || f->generics.count || f->waits)) {
            lower_body(checked, f, checked->program->arena);
        }
    }
}
// Locals keep their declaration numbers even where a path to the end of a scope is dead.
static void keep_reached(Lowering *l) {
    Mir *mir = l->b.mir;
    BasicBlock **work = (BasicBlock **)NEW(&l->scratch, BasicBlock *, mir->block_count);
    size_t count = 1;
    *work = mir->blocks;
    mir->blocks->id = SIZE_MAX;
    for (size_t j = 0; j < count; ++j) {
        const Instruction *end = work[j]->last;
        for (size_t n = 0; n < successor_count(end); ++n) {
            BasicBlock *next = successor(end, n);
            if (next->id != SIZE_MAX) {
                next->id = SIZE_MAX;
                work[count++] = next;
            }
        }
    }
    BasicBlock *block = mir->blocks;
    mir->block_count = 0;
    mir->blocks = mir->end = NULL;
    while (block) {
        BasicBlock *next = block->next;
        if (block->id == SIZE_MAX) {
            append_block(mir, block);
        }
        block = next;
    }
    assert(mir->block_count == count);
}
static bool build_body(Function *f, Lowering l) {
    Arena *storage = l.b.storage;
    f->mir = NEW(storage, Mir, 1);
    *f->mir = (Mir){0};
    l.b.mir = f->mir;
    l.scratch.memory = storage->memory;
    (void)add_local(storage, f->mir, f->result, NULL);
    for (size_t i = 0; i < f->arity; i++) {
        const Type type = f->params[i].type;
        (void)add_local(storage, f->mir, type, f->params[i].name);
        if (needs_drop(type)) {
            cleanup(&l, f->mir->last, NULL);
        }
    }
    place(&l.b, fresh(&l.b));
    into(&l, f->body, 0);
    unwind(&l, NULL, f->body);
    emit(&l.b, (Instruction){.kind = RET});

    if (l.may_skip) {
        keep_reached(&l);
    }
    arena_clear(&l.scratch);
    return l.saw_choice;
}
void lower_body(Checked *checked, Function *f, Arena *storage) {
    if (!f->body || f->invalid || f->mir) {
        return;
    }
    // A type with something wrong in it says too little to hold the body to.
    for (size_t i = 0; i < f->arity; ++i) {
        if (incomplete_layout(f->params[i].type)) {
            f->invalid = true;
            return;
        }
    }
    const size_t start = checked->constants.length, first = f->module->syntax->problem_count;
    Relocation *references = checked->relocations;
    Lowering l = {
        .b = {.storage = storage, .checked = checked}, .function = f, .parameter_count = f->arity};
    if (build_body(f, l)) {
        Mir *all = f->mir;
        checked->constants.length = start;
        checked->relocations = references;
        l.branches = ONE_BRANCH;
        (void)build_body(f, l);
        f->mir->all_branches = all;
    }
    note_declaration(f, first);
}
