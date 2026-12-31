#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

Type object_type(Arena *arena, Bound bound);
Type boxed_type(Type box);
Type box_allocator(Type box);
Expr *fit_dynamic(Checker *c, const Node *n, Type want, Expr *value);
// Whether the trait has a `dyn`, once that states what it has to.
bool has_dyn(Checker *c, const Trait *trait);
bool may_upcast(Type target, Type source);
Type dynamic_type(Checker *c, const Node *n, TypeKind outer);
// The supertrait of an object, or its own trait, with the arguments of `wanted` after `Self`.
const Bound *object_supertrait(Type object, const Bound *wanted);
void settle_objects(Arena *arena, const Trait *trait);
bool check_erasure(Checker *c, const Node *n, Type target, Type owner);
Expr *erase_reference(Checker *c, const Node *n, Type want, Expr *value);
size_t method_slot(const Function *callee);
const VTable *table_at(const Checked *checked, uint64_t offset);
void set_table_layout(Checked *checked, const VTable *table);
VTable *prepare_table(Checked *checked, const Function *caller, Instruction *i);

size_t first_method(const Checked *checked);
Layout table_layout(Type object);
