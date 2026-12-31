#pragma once
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool by_value(const Function *f);
// Whether the closure being checked may not give away `b`, which it captured, at `at`: an error
// then.
// Whether what the closure `f` captures is its own to give away.
bool owns_captured(const Function *f);
// Tells that `b`, which the closure being checked captures and does not own, is given away at `at`.
void cannot_give(Checker *c, const Node *at, const Binding *b);
Expr *check_closure(Checker *c, const Node *n, Type want, Function *named);
Type closure_as(Checker *c, const Node *n, Type closure, Type target, TypeKind passing);
Expr *coerce_closure(Checker *c, const Node *n, Expr *value, Type want);
Expr *closure_receiver(Checker *c, const Node *n, Expr *value);
