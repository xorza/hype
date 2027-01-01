#include "literal.h"
#include "checker.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "sema/value/integer.h"
#include "source/text.h"
#include "syntax/lexer.h"
#include "syntax/node.h"
#include "syntax/number_text.h"
#include "syntax/token.h"

Number number_token(Checker *c, const Node *n) {
    const NumberText text = scan_number(spelling(c->syntax, n->first));
    const Type suffix =
        text.suffix.length ? primitive(copy_text(c->arena, text.suffix)) : unknown_type();
    return (Number){.suffix = suffix, .text = text};
}

bool integer_bits(Number number_value, Sign sign, Type type, uint64_t *bits) {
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

IntegerRead read_integer(Checker *c, const Node *n, Type type, uint64_t *bits) {
    const bool negated = n->kind == N_UNARY && tag_of(n, R_OP) == V_NEG;
    const Node *num = negated ? required(n, R_OPERAND) : n;
    if (num->kind != N_INT) {
        return NO_INTEGER;
    }
    const Number parsed = number_token(c, num);
    if (parsed.suffix.kind != UNKNOWN ? !same_type(parsed.suffix, type) : parsed.text.is_float) {
        return NO_INTEGER;
    }
    const Sign sign = negated ? NEGATIVE : POSITIVE;
    return integer_bits(parsed, sign, type, bits) ? INTEGER_READ : INTEGER_TOO_WIDE;
}

Expr *text_expr(Checker *c, const Node *n, Buffer decoded) {
    Expr *e = make_expr(c, n, LITERAL, reference_to(c->arena, SHARED_REF, primitive("Str")), NULL);
    e->value.text = (Text){.data = decoded.data, .length = decoded.length};
    return e;
}

// Adds what `piece` writes, which is no substitution.
void add_piece(Checker *c, const Node *piece, Buffer *decoded) {
    if (piece->kind == N_LINE_END) {
        repeat(decoded, '\n', 1);
    } else {
        decode_piece(c->syntax, piece->first, decoded);
    }
}

Expr *plain_text(Checker *c, const Node *n) {
    Buffer decoded = {.arena = c->arena};
    for (const Node *p = child(n, R_PIECES); p; p = p->next) {
        add_piece(c, p, &decoded);
    }
    return text_expr(c, n, decoded);
}
