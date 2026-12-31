#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

void wrong_operand(Checker *c, const Node *n, Type type);

Expr *binary_expr(Checker *c, const Node *n, Type want);
Expr *unary_expr(Checker *c, const Node *n, Type want, Expect expect);
