#pragma once

// The associated types that a `dyn` or a bound states of its trait, and of those that one builds
// on, each with the parameter whose node declares it.
#include "base/arena.h"
#include "checker.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"

void stated_elsewhere(Checker *c, const Node *n);
// Has `bound` state what the brackets of `n` do, in the order of the declarations.
bool read_stated(Checker *c, const Node *n, Bound *bound);
bool is_stated(const Parameter *p);
// `bound` with what it states behind the arguments of its trait, as an object has it.
Bound behind_object(Arena *arena, const Bound *bound);
// `bound` with `args` put in for the parameters that it names.
Bound asked_by(Arena *arena, const Bound *bound, Generics args);
// What `bounds`, those of one type, state for the associated type that `node` declares, of the
// trait that `goal` asks of the type: no type where they state none.
Type stated_in(Arena *arena, const Bound *bounds, const Bound *goal, const Node *node);
// The first of `from`, bounds of a trait's `Self`, whose trait declares the associated type `item`.
const Bound *next_giving(const Bound *from, const Parameter *item);
// What the type that `need` asks its trait of has for `item`, by `giving`, a bound of the `Self` of
// that trait.
Type associated_of(Arena *arena, const Bound *need, const Bound *giving, const Parameter *item);
// The first that `need` states, of the type that it asks its trait of. What is not known yet of
// either becomes what the other says.
StatedOther stated_other(Arena *arena, const Bound *need);
// `problem` with the text that says so, and what tells the two types apart.
Problem stating_other(Checker *c, Problem problem, const StatedOther *other);
// The arguments of the trait alone, `Self` among them.
Generics own_arguments(const Bound *bound);
// `bound`, which has its own arguments alone, with those of the types that `object` states that are
// of its trait or of one that it builds on.
void inherit_stated(Arena *arena, Bound *bound, const Bound *object);
bool same_stated(Generics a, Generics b);
// What `object` states for the associated type that `node` declares: no type where it states none.
Type stated_type(Type object, const Node *node);
// Holds what the brackets of `n` state of `object` to what its trait says of each.
void hold_stated(Checker *c, const Node *n, Type object);
// Holds what `bound`, one of `of`, states to what its trait and the bounds beside it say of each.
void hold_stated_bound(Checker *c, const Bound *bound, const Parameter *of);
void check_stated_uses(Checker *c);
