#pragma once
#include "expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/source.h"
#include "syntax/node.h"

Expr *match_expr(Checker *c, const Node *n, Type want, Expect expect);
Expr *check_condition(Checker *c, const Node *n, bool guarded);
// Tells that nothing can read `b`, which a condition binds.
void unread_name(Checker *c, const Binding *b);
Span list_span(const Node *items);
