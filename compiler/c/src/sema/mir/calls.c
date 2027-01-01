#include "calls.h"
#include "base/arena.h"
#include "builder.h"
#include "late_places.h"
#include "mir.h"
#include "operands.h"
#include "primitives.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "values.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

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
void lower_call(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    const Function *callee = expr->value.callee;
    if (callee->intrinsic == ASSERT_TRUE && lower_comparison_assertion(l, expr)) {
        write_unit(l, expr, dest);
        return;
    }
    const bool indirect = expr->kind == CALL_FN;
    size_t arity = callee->arity + (indirect ? 1U : 0U) - (callee->panics_at_caller ? 1U : 0U);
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
    if (callee->panics_at_caller) {
        Operand *all = NEW(l->b.storage, Operand, arity + 1);
        memcpy(all, args, arity * sizeof(*args));
        all[arity++] = panic_place(l, call);
        args = all;
    }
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
void lower_builtin(Lowering *l, const Expr *expr, size_t dest) {
    Operand value = operand(l, expr->first);
    emit_value(l, (Instruction){.kind = INTRINSIC,
                                .at = expr,
                                .type = expr->type,
                                .dest = dest,
                                .args = &value,
                                .data.builtin = {.op = expr->value.operation.op,
                                                 .target = expr->value.operation.target}});
}
