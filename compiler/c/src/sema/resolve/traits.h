#pragma once
#include "base/arena.h"
#include "checker.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "syntax/node.h"
#include "syntax/token.h"

enum { SOLVE_DEPTH_MAX = 128 };
// An associated type that a bound or an object states of `owner`, which has it as another.
typedef struct {
    const char *name;
    Type owner, stated, found;
} StatedOther;
typedef struct {
    const Implementation *impl;
    const Bound *cause;
    const StatedOther *other;
    bool provisional;
    const Note *trace;
    size_t steps;
    enum { NO_PROOF, OPEN_FIELDS, TOO_DEEP, GOAL_TOO_LARGE, CLOSE_ARGUMENT, STATES_OTHER } reason;
    Generics args;
    enum { MISSING, BUILT_IN, ASSUMED, IMPLEMENTED } kind;
} Selection;
Trait *declare_trait(Arena *arena, const Item *item, Lang kind);
void define_trait(Checker *c, Item *item);
// One behind a `dyn` may be written with associated types that it states.
typedef enum { TRAIT_ONLY, EFFECT_ONLY, TRAIT_OR_EFFECT, OF_PARAMETER, BEHIND_DYN } TraitUse;
Bound read_bound(Checker *c, Type self, const Node *n, TraitUse use);
void read_bounds(Checker *c, Generics args, size_t first);
void supertraits(Checker *c, Trait *trait);
void settle_supertraits(Checker *c);
void nested_test(Checker *c, const Node *n);
const Node *trait_item(const Trait *trait, const char *name);
// The name of a function or a type before `node` in `parent` that has its name, or null where none
// has.
const Token *earlier_member(const Syntax *syntax, const Node *parent, const Node *node);
bool repeated_member(Checker *c, const Node *parent, const Node *node);
void trait_items(Checker *c, Trait *trait);
bool implement(Checker *c, const Node *block);
void derive(Checker *c, const Item *item);
typedef enum { ALL_BOUNDS, STATING_BOUNDS } AskedBounds;
const Bound *bounds_of(Checker *c, Type type);
void associated_bounds(const Trait *trait, Generics args, Parameter *p, const Node *node);
Type thread_type(Arena *arena, Type type, ThreadMarks marks);
bool thread_marks(Checker *c, const Node *n, ThreadMarks *out);
Bound goal_for(Arena *arena, Trait *trait, Type owner);
typedef struct {
    const Implementation *impl;
    Generics args;
    bool explicit_impl;
} ImplMatch;
Generics trait_arguments(const Bound *bound);
