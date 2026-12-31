#pragma once
#include "sema/check/expect.h"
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
Expr *check_closure(Checker *c, const Node *n, Expect expect, Function *named);
Expr *coerce_closure(Checker *c, const Node *n, Expr *value, Type want);
Expr *closure_receiver(Checker *c, const Node *n, Expr *value);

Expr *fit_dynamic(Checker *c, const Node *n, Type want, Expr *value);
