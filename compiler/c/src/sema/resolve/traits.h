#pragma once
#include "brought.h"
#include "sema/drive/check.h"

enum { SOLVE_DEPTH_MAX = 128 };

struct Bound {
    Trait *trait;
    Generics args;
    // The associated types that a bound states, each with the parameter whose node declares it.
    // What an object states stands behind the arguments of its trait.
    Generics stated;
    const Node *at;
    Module *module;
    bool inherited, circular;
    Bound *next;
};
typedef struct Association Association;
struct Association {
    const char *name;
    const Node *node;
    KeptType given;
    const Bound *declared_bounds;
    // Whether it is right by them, but for the references that they write.
    bool meets_bounds;
    Association *next;
};
struct Implementation {
    Module *module;
    const Node *node;
    Generics generics;
    Bound header;
    Association *associated;
    Function *methods;
    // The effects that the implementation of one asks through what it keeps.
    Effects effects;
    Implementation *next, *next_block;
};
typedef struct ObjectType ObjectType;
struct Trait {
    const Item *item;
    Checked *checked;
    Associated *projections;
    Lang lang;
    Generics generics;
    Bound *supers;
    Function *methods, *functions;
    Implementation *impls, **impl_tail, *initial;
    ObjectType *objects;
    // The bound that was last followed to this trait, and the next trait that it leads to.
    const Bound *reached_by;
    Trait *next_reached;
    // `order` is of an effect among those of the program, and `read_by` the last question of what a
    // type holds that read the trait.
    size_t order, read_by;
    bool exclusive;
    // Whether it builds on more traits than one may, and is the one that is told of.
    bool builds_on_too_many, cut;
    Solution **solutions;
};
// An associated type that a bound or an object states of `owner`, which has it as another.
typedef struct {
    const char *name;
    Type owner, stated, found;
} StatedOther;
typedef struct {
    const Implementation *impl;
    const Bound *cause;
    const StatedOther *other;
    const Trait *exclusive;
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
void resolve_impls(Checker *c);
void verify_traits(Checker *c);
typedef enum { ALL_BOUNDS, STATING_BOUNDS } AskedBounds;
bool known_bounds_hold(Checker *c, const Node *n, Generics args, AskedBounds asked);
bool wrong_argument(Generics args);
// Whether the arguments hold their bounds, or are asked once each impl is read.
bool require_bounds(Checker *c, const Node *at, Generics args);
void check_type_uses(Checker *c);
const Bound *bounds_of(Checker *c, Type type);
void associated_bounds(Checker *c, Parameter *p, const Node *node);
void check_association(Checker *c, const Implementation *impl, Association *assoc,
                       const Node *decl);
Type impl_type(const Implementation *impl, Association *assoc);
// What `impl` gives for the associated type `name`, unknown where it lacks it, which is told there.
Type type_given(const Implementation *impl, const char *name);
// Holds `type`, which is given at `at` for the associated type that `decl` declares, to what the
// trait of `of` says of it.
bool hold_association(Checker *c, const Bound *of, Type type, const Node *decl, const Node *at);
void refuse_must_close(Checker *c, Type type, const Node *at);
Type thread_type(Arena *arena, Type type, ThreadMarks marks);
bool thread_marks(Checker *c, const Node *n, ThreadMarks *out);
bool check_threads(Checker *c, const Node *n, Type type, ThreadMarks marks);
void check_lang_shapes(Checked *checked);
const char *projection_name(const Parameter *p);
Type projection_owner(const Parameter *p);
Bound goal_for(Arena *arena, Trait *trait, Type owner);
typedef struct {
    const Implementation *impl;
    Generics args;
    bool explicit_impl;
} ImplMatch;
Type project_type(const Bound *goal, const char *name, const Node *node);
bool builtin_trait(const Bound *goal);
ImplMatch matching_impl(Arena *arena, const Bound *goal);
Selection select_impl(Arena *arena, const Bound *goal);
// [`select_impl`], with what `need` states of the trait's associated types held as well.
Selection select_bound(Arena *arena, const Bound *need);
const Selection *known_solution(const Bound *goal);
const Bound *projection_goal(const Parameter *p);
const Association *projection_binding(const Parameter *p, const Implementation *impl);
bool builtin_overlap(const Implementation *impl);
Generics trait_arguments(const Bound *bound);
const char *bound_name(Arena *arena, const Bound *bound);
bool check_requirement(Checker *c, const Node *n, const Bound *bound);
// Whether each argument from the one at `first` on has what its parameter asks, which is told of.
bool satisfies_bounds(Checker *c, const Node *n, Generics args, size_t first);
bool check_arguments(Checker *c, const Node *n, const Function *function, Generics args);
bool check_bounds(Checker *c, const Node *n, const Function *function, Generics args);
Type associated_type(Checker *c, Type base, const Node *path);
Type specialize_assoc(Arena *arena, const Parameter *param, Generics args);
Function *receiver_method(Checker *c, Type owner, const Token *at);
bool possible_method(Checker *c, Type owner, const Token *at);
// The traits that give `owner` a function of the name at `at`, and that the file does not name.
Brought traits_brought(Checker *c, Type owner, const Token *at);
Function *bound_method(Checker *c, Type owner, const Token *at);
Function *trait_method_of_type(Checker *c, Type *owner, const Node *base, const Token *at);
Function *named_method(Function *list, const char *name);
Function *method_of(const Trait *trait, const char *name);
Function *resolve_method(Arena *arena, Function *instance);
