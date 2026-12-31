#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/node.h"

// An associated type that a bound or an object states of `owner`, which has it as another.
typedef struct {
    const char *name;
    Type owner, stated, found;
} StatedOther;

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
// The arguments of the trait alone, `Self` among them.
Generics own_arguments(const Bound *bound);
// `bound`, which has its own arguments alone, with those of the types that `object` states that are
// of its trait or of one that it builds on.
void inherit_stated(Arena *arena, Bound *bound, const Bound *object);
bool same_stated(Generics a, Generics b);
// What `object` states for the associated type that `node` declares: no type where it states none.
Type stated_type(Type object, const Node *node);
Generics with_room(Arena *arena, Generics args, size_t more);
const Argument *argument_of(Generics stated, const Node *node);
Type stated_by_trait(Type object, const Node *node);
