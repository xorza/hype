#include "values.h"
#include "base/arena.h"
#include "bounds.h"
#include "builder.h"
#include "constants.h"
#include "late_places.h"
#include "lower.h"
#include "mir.h"
#include "operands.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "syntax/node.h"
#include <assert.h>
#include <stdlib.h>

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
void lower_binary(Lowering *l, const Expr *expr, size_t dest) {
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
            lower_binary(l, lhs, dest);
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
void lower_unary(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    const Operand value = operand(l, arg);
    emit_value(l, (Instruction){.kind = CALCULATE,
                                .at = expr,
                                .data.op = expr->value.op,
                                .args = (Operand[1]){value},
                                .dest = dest});
}
void lower_length(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    const Operand of = operand(l, arg);
    emit_value(l,
               (Instruction){.kind = LENGTH, .at = expr, .dest = dest, .args = (Operand[1]){of}});
}
void lower_cast(Lowering *l, const Expr *expr, size_t dest) {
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
void lower_parts(Lowering *l, const Expr *expr, size_t dest) {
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
void lower_borrow(Lowering *l, const Expr *expr, size_t dest) {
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
