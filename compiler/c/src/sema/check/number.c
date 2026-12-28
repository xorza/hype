#include "inference.h"
#include "sema/value/float.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static unsigned digit_value(char ch) {
    if (ch >= '0' && ch <= '9') {
        return (unsigned)(ch - '0');
    }
    if (ch >= 'a' && ch <= 'f') {
        return (unsigned)(ch - 'a') + 10;
    }
    if (ch >= 'A' && ch <= 'F') {
        return (unsigned)(ch - 'A') + 10;
    }
    return 16;
}
typedef struct Number {
    Type suffix;
    Text digits;
    unsigned radix;
} Number;
static Number number(Checker *c, const Node *n) {
    Text digits = spelling(c->syntax, n->first);
    unsigned radix = 10;
    if (digits.length >= 2 && digits.data[0] == '0') {
        if (digits.data[1] == 'x') {
            radix = 16;
        }
        if (digits.data[1] == 'o') {
            radix = 8;
        }
        if (digits.data[1] == 'b') {
            radix = 2;
        }
    }
    if (radix != 10) {
        digits.data += 2;
        digits.length -= 2;
    }
    Type suffix = unknown_type();
    for (size_t i = digits.length; i > 0; i--) {
        if (digits.data[i - 1] != '_') {
            continue;
        }
        const char *rest = digits.data + i;
        if (*rest == 'i' || *rest == 'u' || (*rest == 'f' && radix == 10)) {
            suffix =
                primitive(copy_text(c->arena, (Text){.data = rest, .length = digits.length - i}));
            digits.length = i - 1;
        }
        break;
    }
    return (Number){.suffix = suffix, .digits = digits, .radix = radix};
}
static bool integer_bits(Number number_value, Sign sign, Type type, uint64_t *bits) {
    const uint64_t mask = mask_of(type);
    const uint64_t limit = type.kind == SIGNED ? (mask >> 1U) + (sign == NEGATIVE ? 1U : 0U) : mask;
    uint64_t magnitude = 0;
    for (size_t i = 0; i < number_value.digits.length; ++i) {
        const char ch = number_value.digits.data[i];
        if (ch == '_') {
            continue;
        }
        const unsigned digit = digit_value(ch);
        if (digit > limit || magnitude > (limit - digit) / number_value.radix) {
            return false;
        }
        magnitude = magnitude * number_value.radix + digit;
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
Expr *number_literal(Checker *c, const Node *n, Type want, Expect expect, Sign sign) {
    const Node *token = sign == NEGATIVE ? required(n, R_OPERAND) : n;
    const Number parsed = number(c, token);
    const Type type = parsed.suffix.kind == UNKNOWN ? want : parsed.suffix;
    const bool floating = token->kind == N_FLOAT || parsed.suffix.kind == FLOAT;
    const Type inferred = floating ? (Type){.kind = UNBOUND_FLOAT, .bits = 0, .name = "a float"}
                                   : (Type){.kind = UNBOUND_INT, .bits = 0, .name = "an integer"};
    if (type.kind == UNKNOWN && c->invalid_hint) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (type.kind == UNKNOWN || unbound_number(type) || unresolved_projection(type)) {
        const Type pending = type.kind == inferred.kind ? type : number_variable(c, n, inferred);
        Expr *e = make_expr(c, n, LITERAL, pending, NULL);
        Number *saved = NEW(c->arena, Number, 1);
        *saved = parsed;
        e->value.number = saved;
        return e;
    }
    if (floating ? type.kind != FLOAT : !integer(type)) {
        mismatch(c, n, expect == RETURNED ? result_type(c) : type, inferred.name);
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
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
        fits = parse_float(type.bits, parsed.digits, &e->value.bits);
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
    const Type from = value->type;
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
