#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// Says how each closure of the body that was left open is given its captures, and what each use of
// it is.
// Whether a type that the signature writes is reported.
bool holds_unknown(const Function *f);
// Whether something of what a call of `f` is held to is not known: a type, or a bound.
bool is_misread(const Function *f);
Type function_type(Checker *c, const Node *n);
Type signature_type(Arena *arena, Function *f, const Checked *qualify);
Type substitute_function(Arena *arena, Generics args, Type pattern);
bool accepts_regions(const Function *given, const Function *target);
