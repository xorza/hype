#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/node.h"

Type object_type(Arena *arena, Bound bound);
Type boxed_type(Type box);
Type box_allocator(Type box);
bool may_upcast(Type target, Type source);
// The supertrait of an object, or its own trait, with the arguments of `wanted` after `Self`.
const Bound *object_supertrait(Type object, const Bound *wanted);
void settle_objects(Arena *arena, const Trait *trait);
size_t method_slot(const Function *callee);
const VTable *table_at(const Checked *checked, uint64_t offset);
void set_table_layout(Checked *checked, const VTable *table);

size_t first_method(const Checked *checked);
Layout table_layout(Type object);

bool has_supertrait(Type object, const Trait *trait);
bool lends_self(const Node *self);
Bound asked_behind(Arena *arena, Type object, Type owner);
size_t table_count(Type object);
VTable *find_table(const Checked *checked, Type object, Type owner);
VTable *table_for(Checked *checked, Type object, Type owner);
bool weaker(Type target, Type source);
