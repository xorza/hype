#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

Trait *declare_trait(Arena *arena, const Item *item, Lang kind);
void define_trait(Checker *c, Item *item);
// One behind a `dyn` may be written with associated types that it states.
typedef enum { TRAIT_ONLY, EFFECT_ONLY, TRAIT_OR_EFFECT, OF_PARAMETER, BEHIND_DYN } TraitUse;
Bound read_bound(Checker *c, Type self, const Node *n, TraitUse use);
void read_bounds(Checker *c, Generics args, size_t first);
void supertraits(Checker *c, Trait *trait);
void settle_supertraits(Checker *c);
void nested_test(Checker *c, const Node *n);
// The name of a function or a type before `node` in `parent` that has its name, or null where none
// has.
const Token *earlier_member(const Syntax *syntax, const Node *parent, const Node *node);
bool repeated_member(Checker *c, const Node *parent, const Node *node);
void trait_items(Checker *c, Trait *trait);
bool implement(Checker *c, const Node *block);
void derive(Checker *c, const Item *item);
const Bound *bounds_of(Checker *c, Type type);
bool thread_marks(Checker *c, const Node *n, ThreadMarks *out);
