#pragma once
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/text.h"
#include "syntax/node.h"

typedef enum { POSITIVE, NEGATIVE } Sign;

void finish_number(Checker *c, Expr *expr);
bool read_integer(Checker *c, const Node *n, Type type, uint64_t *bits);
Expr *number_literal(Checker *c, const Node *n, Type want, Sign sign);
Expr *number_conversion(Checker *c, const Node *n, const Node *base, Type to, Builtin op);
Builtin builtin_method(Text name);
// Whether `op` is a method that every number of the kind of `type` has.
bool number_method(Builtin op, Type type);
