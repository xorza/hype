#pragma once
#include "sema/drive/check.h"

Expr *capture_value(Checker *c, Expr *value);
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
// Says how each closure of the body that was left open is given its captures, and what each use of
// it is.
void settle_environments(Checker *c);
// Whether a type that the signature writes is reported.
bool holds_unknown(const Function *f);
// Whether something of what a call of `f` is held to is not known: a type, or a bound.
bool is_misread(const Function *f);
Type function_type(Checker *c, const Node *n);
Type signature_type(Arena *arena, Function *f, const Checked *qualify);
Type substitute_function(Arena *arena, Generics args, Type pattern);
bool accepts_regions(const Function *given, const Function *target);
