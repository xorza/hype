#pragma once
#include "mir.h"
#include "traits.h"

Type object_type(Arena *arena, Bound bound);
Type boxed_type(Type box);
Expr *fit_dynamic(Checker *c, const Node *n, Type want, Expr *value);
bool may_upcast(Type target, Type source);
Type dynamic_type(Checker *c, const Node *n, TypeKind outer);
const Bound *dynamic_bound(Type object, const Trait *trait);
bool check_erasure(Checker *c, const Node *n, Type target, Type owner);
Expr *erase_reference(Checker *c, const Node *n, Type want, Expr *value);
size_t method_slot(const Function *callee);
VTable *prepare_table(Checked *checked, const Function *caller, Instruction *i);
