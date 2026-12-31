#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool arguments(Checker *c, const Node *n, size_t arity);
// Whether what names `f` is held to nothing, for what is told of its declaration: a value parameter
// of a wrong type leaves what each call states unknown.
bool held_to_none(const Function *f);

// Refuses `f` at `n`, called or as a value, where it is a `comptime fn` and a program runs the body
// being checked.
void refuse_comptime_fn(Checker *c, const Node *n, const Function *f);
Expr *check_argument(Checker *c, const Node *n, Expect expect);
Expr *failed_call(Checker *c, const Node *n);
Expr *check_call(Checker *c, const Node *n, Expect expect);
