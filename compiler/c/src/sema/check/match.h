#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/source.h"
#include "syntax/node.h"

Expr *match_expr(Checker *c, const Node *n, Type want, Expect expect);
Expr *check_condition(Checker *c, const Node *n, bool guarded);
Span list_span(const Node *items);
