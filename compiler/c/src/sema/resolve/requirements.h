#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/types/solve.h"
#include "syntax/node.h"

bool known_bounds_hold(Checker *c, const Node *n, Generics args, AskedBounds asked);
// Whether the arguments hold their bounds, or are asked once each impl is read.
bool require_bounds(Checker *c, const Node *at, Generics args);
void check_type_uses(Checker *c);
bool check_threads(Checker *c, const Node *n, Type type, ThreadMarks marks);
bool check_requirement(Checker *c, const Node *n, const Bound *bound);
// Whether each argument from the one at `first` on has what its parameter asks, which is told of.
bool satisfies_bounds(Checker *c, const Node *n, Generics args, size_t first);
bool check_arguments(Checker *c, const Node *n, const Function *function, Generics args);
bool check_bounds(Checker *c, const Node *n, const Function *function, Generics args);
