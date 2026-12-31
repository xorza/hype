#include "lower_operator.h"
#include "base/arena.h"
#include "lower.h"
#include "mir.h"
#include "sema/check/format.h"
#include "sema/drive/check.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/traits.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

static BasicBlock *assign_operator(Builder *b, Instruction value, BasicBlock *next) {
    BasicBlock *start = fresh(b);
    place(b, start);
    emit(b, value);
    jump(b, next);
    return start;
}

static BasicBlock *ordering(Builder *b, const Instruction *call, Operand left, Operand right) {
    const Type result = call->data.call->callee->result;
    assert(result.kind == ENUM_TYPE);
    assert(record_of(result)->variant_count == 3);
    BasicBlock *outcomes[3] = {0};
    for (size_t i = 0; i < 3; ++i) {
        Expr *variant = new_expr(b->arena, call->at->node, VARIANT, result, NULL);
        variant->value.variant = &record_of(result)->variants[i];
        outcomes[i] = assign_operator(
            b, (Instruction){.kind = ASSEMBLE, .at = variant, .dest = call->dest}, call->target);
    }
    const Type boolean = primitive("bool");
    BasicBlock *otherwise = outcomes[2];
    for (size_t i = 2; i > 0; --i) {
        const size_t slot = add_local(b->arena, b->mir, boolean, NULL);
        BasicBlock *test = fresh(b);
        place(b, test);
        emit(b, (Instruction){.kind = CALCULATE,
                              .data.op = i == 1 ? V_LT : V_EQ,
                              .at = call->at,
                              .args = (Operand[2]){left, right},
                              .dest = slot});
        emit(b, (Instruction){.kind = SWITCH,
                              .args = (Operand[1]){{.slot = slot, .type = boolean}},
                              .target = outcomes[i - 1],
                              .data.branch = &(Branch){.value = 1, .other = otherwise}});
        otherwise = test;
    }
    return otherwise;
}

bool lower_operator(Checked *checked, Mir *mir, Instruction *call) {
    const Function *f = call->data.call->callee;
    if (!f->origin || !f->impl_count) {
        return false;
    }
    const Lang lang = f->trait->lang;
    if (lang != LI_INTO_ITERATOR && lang != LI_SHOW && (lang < LI_ADD || lang > LI_ORD)) {
        return false;
    }
    Bound goal = {.trait = f->trait, .args = f->generics};
    goal.args.count = f->impl_count;
    Arena *arena = checked->program->arena;
    if (select_impl(arena, &goal).kind != BUILT_IN) {
        return false;
    }
    if (lang == LI_SHOW) {
        return lower_show(checked, mir, call);
    }
    const Text name = spelling(f->module->syntax, token_of(f->node, R_NAME));
    Builder builder = {.arena = arena, .mir = mir, .checked = checked};
    if (lang == LI_INTO_ITERATOR) {
        if (call->data.call->arity != 1 || !equals(name, "into_iter")) {
            return false;
        }
        const Instruction value = {
            .kind = COPY, .at = call->at, .dest = call->dest, .args = (Operand[1]){call->args[0]}};
        BasicBlock *first = assign_operator(&builder, value, call->target);
        *call = (Instruction){.kind = GOTO, .target = first};
        return true;
    }
    const bool cmp = lang == LI_ORD && equals(name, "cmp");
    Tag tag = V_PRIVATE;
    for (Tag op = V_NEG; op <= V_SHR_ASSIGN; op++) {
        if (operator_of(op).lang == lang && equals(name, operator_of(op).name)) {
            tag = op;
            break;
        }
    }
    const bool unary = tag == V_NEG || tag == V_NOT;
    if ((!cmp && tag == V_PRIVATE) || call->data.call->arity != (unary ? 1U : 2U)) {
        return false;
    }
    Operand operands[2] = {call->args[0]};
    Instruction value = {
        .kind = CALCULATE, .at = call->at, .data.op = tag, .dest = call->dest, .args = operands};
    if (!unary) {
        operands[1] = call->args[1];
    }
    if (lang == LI_EQ || lang == LI_ORD) {
        operands[0] = pointed_to(arena, operands[0]);
        operands[1] = pointed_to(arena, operands[1]);
    } else if (tag > V_ASSIGN) {
        operands[0] = pointed_to(arena, operands[0]);
        value.dest = operands[0].slot;
        value.field = operands[0].field;
        value.data.op = assignment_op(tag);
    }
    BasicBlock *first = cmp ? ordering(&builder, call, operands[0], operands[1])
                            : assign_operator(&builder, value, call->target);
    *call = (Instruction){.kind = GOTO, .target = first};
    return true;
}
// A built-in reached through a trait object needs an entry in its table.
void operator_method_body(Checked *checked, Function *f) {
    Bound goal = {.trait = f->trait, .args = f->generics};
    goal.args.count = f->impl_count;
    Arena *arena = checked->program->arena;
    if (!f->impl_count || select_impl(arena, &goal).kind != BUILT_IN) {
        return;
    }
    Mir *mir = NEW(arena, Mir, 1);
    *mir = (Mir){0};
    Builder b = {.arena = arena, .mir = mir, .checked = checked, .function = f};
    add_local(arena, mir, f->result, NULL);
    Operand *args = NEW(arena, Operand, f->arity);
    for (size_t j = 0; j < f->arity; j++) {
        Type type = f->params[j].type;
        args[j] = (Operand){
            .type = type, .slot = add_local(arena, mir, type, NULL), .moving = !copyable(type)};
    }
    Expr *op = new_expr(arena, f->node, CALL, f->result, NULL);
    op->value.callee = f;
    BasicBlock *start = fresh(&b), *done = fresh(&b);
    place(&b, start);
    Instruction *call =
        emit(&b, (Instruction){.kind = INVOKE,
                               .at = op,
                               .dest = 0,
                               .args = args,
                               .target = done,
                               .data.call = &(Invocation){.callee = f, .arity = f->arity}});
    place(&b, done);
    emit(&b, (Instruction){.kind = RET});
    if (lower_operator(checked, mir, call)) {
        // A built-in has MIR in place of the trait's default body, even when that body reflects.
        f->reflecting = false;
        f->body = op;
        f->mir = mir;
        finish_body(checked, f);
    }
}
