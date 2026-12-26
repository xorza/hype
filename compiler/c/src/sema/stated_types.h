#pragma once
#include "traits.h"

// The associated types that a `dyn` states of its trait, and of those that one builds on, stand
// behind the arguments of the trait in its bound, each with the parameter whose node declares it.

void stated_elsewhere(Checker *c, const Node *n);
// Adds to `bound` what the brackets of `n` state, in the order of the declarations.
bool read_stated(Checker *c, const Node *n, Bound *bound);
bool is_stated(const Parameter *p);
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
void check_stated_uses(Checker *c);
