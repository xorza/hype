#include "number.h"
#include "base/arena.h"
#include "expect.h"
#include "inference.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/literal.h"
#include "sema/types/type.h"
#include "sema/value/decimal.h"
#include "source/text.h"
#include "syntax/node.h"
#include <assert.h>
#include <string.h>

static void convert_number(Checker *c, Expr *e, Number parsed);
Expr *number_literal(Checker *c, const Node *n, Expect expect, Sign sign) {
    const Node *token = sign == NEGATIVE ? required(n, R_OPERAND) : n;
    const Number parsed = number_token(c, token);
    const Type type = parsed.suffix.kind == UNKNOWN ? expect.want : parsed.suffix;
    const bool floating = token->kind == N_FLOAT || parsed.suffix.kind == FLOAT;
    const Type inferred = floating ? (Type){.kind = UNBOUND_FLOAT, .bits = 0, .name = "a float"}
                                   : (Type){.kind = UNBOUND_INT, .bits = 0, .name = "an integer"};
    if (type.kind == UNKNOWN && expect.state != SOUND) {
        return wrong_expr(c, n, NULL);
    }
    // One whose place states no number's type is told of there.
    if (floating ? type.kind != FLOAT : !integer(type)) {
        const Type pending = type.kind == inferred.kind ? type : number_variable(c, n, inferred);
        Expr *e = make_expr(c, n, LITERAL, pending, NULL);
        Number *saved = NEW(c->arena, Number, 1);
        *saved = parsed;
        e->value.number = saved;
        return e;
    }
    Expr *e = make_expr(c, n, LITERAL, type, NULL);
    convert_number(c, e, parsed);
    return e;
}
void finish_number(Checker *c, Expr *e) {
    convert_number(c, e, *e->value.number);
}
static void convert_number(Checker *c, Expr *e, Number parsed) {
    const Type type = e->type;
    const Node *n = e->node;
    const Sign sign = n->kind == N_UNARY ? NEGATIVE : POSITIVE;
    const bool floating = type.kind == FLOAT;
    e->value.bits = 0;
    bool fits = false;
    if (floating) {
        fits = parse_float(type.bits, parsed.text.digits, &e->value.bits);
        if (sign == NEGATIVE) {
            e->value.bits ^= UINT64_C(1) << (type.bits - 1U);
        }
    } else {
        fits = integer_bits(parsed, sign, type, &e->value.bits);
    }
    if (!fits) {
        check_error(c, n, COMBINE(c->arena, "this number does not fit `", type.name, "`"));
    }
}
