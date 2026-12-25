#pragma once
#include "mir.h"
#include "traits.h"

Type object_type(Arena *arena, Bound bound);
Type dynamic_type(Checker *c, const Node *n);
const Bound *dynamic_bound(Type object, const Trait *trait);
Expr *erase_reference(Checker *c, const Node *n, Type want, Expr *value);
size_t method_slot(const Function *callee);
VTable *prepare_table(Checked *checked, Instruction *i);
