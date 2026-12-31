#pragma once
#include "expect.h"
#include "reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

Expr *comptime_expr(Checker *c, const Node *n, Type want, Expect expect);
void advance(Expansion *item);
// Has the names of the loops and the conditions around `item` stand for what they do there.
void enter_item(Checker *c, const Expansion *item);
UnrolledList expand_list(Checker *c, const Node *list, Role role);
