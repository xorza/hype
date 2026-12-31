#pragma once
#include "base/arena.h"
#include "expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

Type read_array(Checker *c, const Node *n);
Expr *array_literal(Checker *c, const Node *n, Type want, Expect expect);
Expr *index_expr(Checker *c, const Node *n);
bool can_unsize(Arena *arena, Type want, Type found);
