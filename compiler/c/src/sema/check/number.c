#include "number.h"
#include "base/arena.h"
#include "call.h"
#include "expect.h"
#include "expr.h"
#include "fallible.h"
#include "inference.h"
#include "sema/hir/hir.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/types/type.h"
#include "sema/value/decimal.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/number_text.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

typedef struct Number {
    Type suffix;
    NumberText text;
} Number;
static Number number(Checker *c, const Node *n) {
    const NumberText text = number_text(spelling(c->syntax, n->first));
    const Type suffix =
        text.suffix.length ? primitive(copy_text(c->arena, text.suffix)) : unknown_type();
    return (Number){.suffix = suffix, .text = text};
}
static bool integer_bits(Number number_value, Sign sign, Type type, uint64_t *bits) {
    const uint64_t mask = mask_of(type);
    const uint64_t limit = type.kind == SIGNED ? (mask >> 1U) + (sign == NEGATIVE ? 1U : 0U) : mask;
    uint64_t magnitude = 0;
    if (!whole_number(number_value.text, limit, &magnitude)) {
        return false;
    }
    if (type.kind == UNSIGNED && sign == NEGATIVE && magnitude) {
        return false;
    }
    *bits = sign == NEGATIVE ? (0 - magnitude) & mask : magnitude;
    return true;
}
bool read_integer(Checker *c, const Node *n, Type type, uint64_t *bits) {
    const bool negated = n->kind == N_UNARY && tag_of(n, R_OP) == V_NEG;
    const Node *num = negated ? required(n, R_OPERAND) : n;
    if (num->kind != N_INT) {
        return false;
    }
    const Number parsed = number(c, num);
    if (parsed.suffix.kind != UNKNOWN && !same_type(parsed.suffix, type)) {
        return false;
    }
    const Sign sign = negated ? NEGATIVE : POSITIVE;
    return integer_bits(parsed, sign, type, bits);
}
static void convert_number(Checker *c, Expr *e, Number parsed);
Expr *number_literal(Checker *c, const Node *n, Type want, Sign sign) {
    const Node *token = sign == NEGATIVE ? required(n, R_OPERAND) : n;
    const Number parsed = number(c, token);
    const Type type = parsed.suffix.kind == UNKNOWN ? want : parsed.suffix;
    const bool floating = token->kind == N_FLOAT || parsed.suffix.kind == FLOAT;
    const Type inferred = floating ? (Type){.kind = UNBOUND_FLOAT, .bits = 0, .name = "a float"}
                                   : (Type){.kind = UNBOUND_INT, .bits = 0, .name = "an integer"};
    if (type.kind == UNKNOWN && c->invalid_hint) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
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
        check_error(c, n, combine(c->arena, "this number does not fit `", type.name, "`"));
    }
}
Expr *number_conversion(Checker *c, const Node *n, const Node *base, Type to, Builtin op) {
    if (!arguments(c, n, 1)) {
        return make_expr(c, n, CALL, unknown_type(), NULL);
    }
    const Node *arg = required(n, R_ARGS);
    // It states its own type, whatever is wrong with the place of the call.
    const bool outer = c->invalid_hint;
    c->invalid_hint = false;
    Expr *value = check_argument(c, arg, unknown_type(), GIVEN);
    c->invalid_hint = outer;
    if (!known_for(c, value->type, LI_NONE, arg)) {
        return make_expr(c, n, CALL, unknown_type(), NULL);
    }
    const Type from = resolve_type(c->arena, value->type);
    if (from.kind == UNKNOWN || from.kind == NEVER) {
        return value;
    }
    const size_t before = c->syntax->error_count;
    if (to.kind == CHARACTER) {
        if (!integer(from) && from.kind != UNBOUND_INT) {
            check_error(c, arg,
                        combine(c->arena,
                                "a `char` is made of its number, an integer, and this is ",
                                type_phrase(c->arena, from), ""));
        }
    } else if (from.kind == CHARACTER) {
        if (op != EXACT || strcmp(to.name, "u32") != 0) {
            check_error(c, arg, "a `char` becomes a number by `u32.from` alone");
        }
    } else if (op == WRAPPING &&
               (from.kind == FLOAT || from.kind == UNBOUND_FLOAT || to.kind == FLOAT)) {
        const bool target = to.kind == FLOAT;
        check_error(c, target ? base : arg,
                    combine(c->arena, "`wrapping_from` keeps the low bits of an integer, and ",
                            type_phrase(c->arena, target ? to : from), " is a float"));
    } else if (!numeric(from) && !unbound_number(from)) {
        const char *start = combine(c->arena, "`",
                                    op == FITS       ? "checked_from"
                                    : op == WRAPPING ? "wrapping_from"
                                                     : "from",
                                    "` converts a number, and this is ");
        check_error(c, arg, combine(c->arena, start, type_phrase(c->arena, from), ""));
    }
    if (before != c->syntax->error_count) {
        return make_expr(c, n, CALL, unknown_type(), NULL);
    }
    if (op == FITS) {
        return checked_conversion(c, n, to, value);
    }
    return builtin_expr(c, n, op, to, value);
}
Builtin builtin_method(Text name) {
    static const char *const methods[BUILTIN_COUNT] = {[EXACT] = "from",
                                                       [FITS] = "checked_from",
                                                       [WRAPPING] = "wrapping_from",
                                                       [WRAP_ADD] = "wrapping_add",
                                                       [WRAP_SUB] = "wrapping_sub",
                                                       [WRAP_MUL] = "wrapping_mul",
                                                       [COUNT_ONES] = "count_ones",
                                                       [LEADING_ZEROS] = "leading_zeros",
                                                       [TRAILING_ZEROS] = "trailing_zeros",
                                                       [SQUARE_ROOT] = "sqrt",
                                                       [FLOOR] = "floor",
                                                       [CEIL] = "ceil",
                                                       [TRUNC] = "trunc",
                                                       [MUL_ADD] = "mul_add"};
    for (size_t i = 0; i < BUILTIN_COUNT; ++i) {
        if (equals(name, methods[i])) {
            return (Builtin)i;
        }
    }
    return BUILTIN_COUNT;
}
bool number_method(Builtin op, Type type) {
    if (op >= SQUARE_ROOT && op <= MUL_ADD) {
        return type.kind == FLOAT || type.kind == UNBOUND_FLOAT;
    }
    const bool is_bits = op >= COUNT_ONES && op <= TRAILING_ZEROS;
    const bool wraps = op >= WRAP_ADD && op <= WRAP_MUL;
    return (is_bits || wraps) && (integer(type) || type.kind == UNBOUND_INT);
}
