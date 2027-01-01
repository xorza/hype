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
// Which of the two `type` is, where it is an `Option` or a `Result`.
Lang form_of(Type type);
// What the block that is the body of the function being checked gives.
Expect end_expect(const Checker *c);
// `Ok(())` as the function being checked returns it, or NULL where that holds another value.
Expr *ok_unit(Checker *c, const Node *n);
// What a function gives that returns an `Option` or a `Result`, after a `return` or at the end of
// its body, as `expect` says. Each branch of it gives its own, so one that ends in another's result
// hands that over as it is.
Expr *result_value(Checker *c, const Node *n, Expect expect);
// `e`, which is no branch, as that.
Expr *give_result(Checker *c, const Node *n, Expr *e, Expect expect);
// The status that a run gives, a constant.
Expr *run_status(Checker *c, const Node *n, uint64_t status);
