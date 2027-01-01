#pragma once
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/number_text.h"

typedef enum { POSITIVE, NEGATIVE } Sign;

typedef struct Number {
    Type suffix;
    NumberText text;
} Number;

// The literal `n`, which has no substitution.
Expr *plain_text(Checker *c, const Node *n);
// Whether `n` is an integer literal of `type`, and whether that holds it: `bits` is what it is
// then.
typedef enum { NO_INTEGER, INTEGER_TOO_WIDE, INTEGER_READ } IntegerRead;
IntegerRead read_integer(Checker *c, const Node *n, Type type, uint64_t *bits);
Number number_token(Checker *c, const Node *n);
bool integer_bits(Number number_value, Sign sign, Type type, uint64_t *bits);
Expr *text_expr(Checker *c, const Node *n, Buffer decoded);
void add_piece(Checker *c, const Node *piece, Buffer *decoded);
