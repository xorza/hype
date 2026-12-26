#pragma once
#include "check.h"

Expr *capture_value(Checker *c, Expr *value);
bool by_value(const Function *f);
void moved_capture(Checker *c, const Node *at, const Binding *b);
Expr *check_closure(Checker *c, const Node *n, Type want, Function *named);
Type closure_as(Checker *c, const Node *n, Type closure, Type target, TypeKind passing);
Expr *coerce_closure(Checker *c, const Node *n, Expr *value, Type want);
Expr *closure_receiver(Checker *c, const Node *n, Expr *value);
Type function_type(Checker *c, const Node *n);
Type signature_type(Arena *arena, Function *f);
Type substitute_function(Arena *arena, Generics args, Type pattern);
bool accepts_regions(const Function *given, const Function *target);
bool same_given(const Function *a, const Function *b);
bool same_signature(const Function *a, const Function *b);
