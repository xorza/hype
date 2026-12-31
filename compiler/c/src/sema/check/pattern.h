#pragma once
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool destructures(Checker *c, const Node *pattern);
bool partial_pattern(Checker *c, const Node *pat);
Expr *pattern_subject(Checker *c, Expr *value);
// `NULL` for the name of a constant, which is told and binds nothing.
Binding *pattern_binding(Checker *c, const Node *n, Type type);
Expr *check_pattern(Checker *c, const Node *pat, Type type, const Binding *outer);
// Tells of each part of `value` that `pattern` binds and that is not copied out of a place.
void check_parts(Checker *c, const Expr *pattern, const Expr *value);
// Whether `pattern` lends a part of `value` as `&mut`, which is told of where a `&` leads to it.
bool lends_part(Checker *c, const Expr *pattern, Expr *value);
bool expand_patterns(Checker *c, Expr *arm, size_t arity);
