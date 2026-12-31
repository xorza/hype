#pragma once
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool builtin_operand(Type type);
bool text_equality(Checker *c, const Node *n);
Expr *index_trait(Checker *c, const Node *n, Expr *base, const Node *index);
Expr *mutable_index(Checker *c, Expr *call);
// `e`, a reference that is given to a place of the type `want`, as the call of the `View` of what
// it refers to, where what that gives is of the type and it is not itself; else NULL.
Expr *viewed(Checker *c, Expr *e, Type want);
Expr *unary_trait(Checker *c, const Node *n, Expr *arg);
Expr *binary_trait(Checker *c, const Node *n, Expr *left);
Expr *mixed_call(Checker *c, const Node *n, Expr *left, Expr *right);
bool mixed_operator(Checker *c, Tag tag, Type left, Type right);
