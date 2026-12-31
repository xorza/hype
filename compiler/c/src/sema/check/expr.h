#pragma once
#include "expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

void check_error(Checker *c, const Node *n, const char *message);
Expr *make_expr(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first);
// The block of statements that gives no value.
Expr *statements(Checker *c, const Node *n, Expr *first);
size_t node_count(const Node *nodes);
Expr *builtin_expr(Checker *c, const Node *n, Builtin op, Type result, Expr *value);
// `e` as a value of `want`, as what is taken in the place of one is made it, or as it is.
Expr *coerce(Checker *c, const Node *n, Expr *e, Type want);
void type_mismatch(Checker *c, const Node *n, Type want, Type actual);
bool require_type(Checker *c, const Node *n, Type want, Type actual);
// What a block or an arm gives: a value, also where the whole may be a place.
Expr *check_tail(Checker *c, const Node *n, Type want, Expect expect);
Expr *check_as(Checker *c, const Node *n, Type want, Expect expect);
// Whether `n` names a binding or a generic parameter, where one of a type is told of as a value.
bool stands_for_value(const Checker *c, const Node *n);

void name_error(Checker *c, const Token *at, const char *reason);
Expr *check_expr(Checker *c, const Node *n, Type want);
void mismatch(Checker *c, const Node *n, Type want, const char *found);
Expr *infer_expression(Checker *c, const Node *n, Type want, Expect expect);
// Holds what is inferred of an expression to what its place takes, or tells of it.
Expr *hold_to(Checker *c, const Node *n, Expr *e, Type want, Expect expect);
// Checks what is written where no value has a place, which the tree of the body leaves out.
void check_aside(Checker *c, const Node *n, Type want, Expect expect);
