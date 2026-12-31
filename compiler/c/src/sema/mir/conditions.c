#include "conditions.h"
#include "arms.h"
#include "builder.h"
#include "lower.h"
#include "mir.h"
#include "operands.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "syntax/node.h"
#include "values.h"
#include <assert.h>
#include <stdlib.h>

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
void lower_if(Lowering *l, const Expr *expr, size_t dest) {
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
void lower_test(Lowering *l, const Expr *expr, size_t dest) {
    if (!binds(expr)) {
        lower_binary(l, expr, dest);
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
