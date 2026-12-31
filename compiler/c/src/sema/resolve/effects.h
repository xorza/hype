#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

typedef enum { OF_FUNCTION, OF_EXTERNAL, OF_FN_TYPE, OF_IMPL, OF_CALL, OF_SET } UsesOf;

void check_default(Checker *c, Implementation *impl);
// The set of effects that `use` names, if it is one.
const Item *set_named(const Module *module, const Node *use);
// How many effects `uses` names at most, those of a set each.
size_t effects_named(const Module *module, const Node *uses);
void read_effect_set(Checker *c, const Item *item);
void read_effects(Checker *c, Function *f);
void read_impl_effects(Checker *c, Implementation *impl);
void no_impl_effects(Checker *c, const Node *impl);
void effect_parameters(Checker *c, Function *f);
Type erased(Arena *arena, Trait *trait);
bool read_uses(Checker *c, const Node *uses, UsesOf of, Effects *effects);
