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

// Refuses `f` at `n`, called or as a value, where the body being checked runs elsewhere than it: a
// `comptime fn` where a program runs the body, and a `gpu fn` where no GPU does.
void refuse_elsewhere(Checker *c, const Node *n, const Function *f);
// Where the body being checked runs, a closure's as the function that it is in.
Tag stage_here(const Checker *c);
// Whether `f` runs where the body being checked does, on the processor or on a GPU.
bool suits(const Checker *c, const Function *f);
// The type of an index and a length where the body being checked runs.
Type index_type(const Checker *c);
Expr *check_argument(Checker *c, const Node *n, Expect expect);
Expr *failed_call(Checker *c, const Node *n);
Expr *check_call(Checker *c, const Node *n, Expect expect);
