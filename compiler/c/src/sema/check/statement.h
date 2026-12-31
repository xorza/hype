#pragma once
#include "expect.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

// Whether a call that a `defer` runs later is around the place, which no jump leaves.
bool in_deferred(const Checker *c);
Binding *bind_name(Checker *c, const Token *at, Type type);
// Has the name at `at` stand for `constant` from here on. The body holds no binding for it.
Binding *bind_constant(Checker *c, const Token *at, Constant *constant);
Binding *bind_local(Checker *c, const Node *pat, Type type);
Expr *let_pattern(Checker *c, const Node *n, const Node *pat, Expr *value, Type type);

Expr *check_block(Checker *c, const Node *n, Type want, Expect expect);
Expr *no_value(Checker *c, const Node *n);
Expr *let_statement(Checker *c, const Node *n);
Expr *if_expr(Checker *c, const Node *n, Type want, Expect expect);
Expr *while_loop(Checker *c, const Node *n);
Expr *leave_loop(Checker *c, const Node *n);
Expr *return_expr(Checker *c, const Node *n);
Expr *defer_call(Checker *c, const Node *n);
// What a type given to an attribute makes, or null where none is.
Expr *attribute_value(Checker *c, const Node *n, Type want);
