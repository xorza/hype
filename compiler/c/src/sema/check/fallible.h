#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// Tells of what gives no value and stands in no braces after an `else`.
void bare_exit(Checker *c, const Node *n);
Expr *match_arm(Checker *c, const Node *n, Expr *pat, Expr *value);
Type result_type(const Checker *c);
bool told_result(const Checker *c);
// How `e` is written for a place of the type `want`, an `Option` or a `Result` that holds such a
// value, as `` `Some(x)` ``: NULL where it would not fit so either.
const char *wrapped_text(Checker *c, const Node *n, Expr *e, Type want);
// The name of the variant of `result`, an `Option` or a `Result`, that holds a value.
const char *wrapper(Type result);
Expr *checked_conversion(Checker *c, const Node *n, Type to, Expr *value);
// `Some(value)`, or `None` where that is NULL, of an `Option` of a `type`, as what `gives` names
// does.
Expr *option_value(Checker *c, const Node *n, Type type, Expr *value, const char *gives);
Expr *split_fallible(Checker *c, const Node *n, Expect expect);
Expr *make_variant(Checker *c, const Node *n, Type type, size_t which, Expr *value);
Expr *fail_expr(Checker *c, const Node *n);
// The status that a run gives, a constant.
Expr *run_status(Checker *c, const Node *n, uint64_t status);
