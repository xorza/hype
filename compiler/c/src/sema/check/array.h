#pragma once
#include "base/arena.h"
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// The array of `values`, which `n` lists.
Expr *array_literal(Checker *c, const Node *n, const Node *values, Expect expect);
// The first of the indices that `arg`, in the brackets of an index, lists, or NULL. An array is
// told of, and taken for the list that is meant.
const Node *indices_of(Checker *c, const Node *arg);
Expr *index_expr(Checker *c, const Node *n);
bool can_unsize(Arena *arena, Type want, Type found);
