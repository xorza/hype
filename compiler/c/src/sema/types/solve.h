#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/stated.h"
#include "syntax/token.h"

enum { SOLVE_DEPTH_MAX = 128 };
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
typedef struct {
    const Implementation *impl;
    Generics args;
    bool explicit_impl;
} ImplMatch;
typedef enum { ALL_BOUNDS, STATING_BOUNDS } AskedBounds;

bool wrong_argument(Generics args);
// Whether the language gives `type`, a number, a `bool` or a `char`, the trait of `lang`.
bool provided(Lang lang, Type type);
bool shut_out(Arena *arena, const Implementation *impl, size_t nth, Type type);
bool builtin_trait(const Bound *goal);
ImplMatch matching_impl(Arena *arena, const Bound *goal);
Selection select_impl(Arena *arena, const Bound *goal);
// [`select_impl`], with what `need` states of the trait's associated types held as well.
Selection select_bound(Arena *arena, const Bound *need);
bool builtin_overlap(const Implementation *impl);
const char *bound_name(Arena *arena, const Bound *bound);
bool record_copy(Type type);
// Whether no impl of `Copy` is for the struct or the enum `type`, whatever is still open in it.
bool never_copied(Type type);

Type thread_type(Arena *arena, Type type, ThreadMarks marks);
Bound goal_for(Arena *arena, Trait *trait, Type owner);
bool thread_trait(Lang lang);
Bound thread_goal(Arena *arena, const Checked *checked, Lang lang, Type type);
bool bound_may_hold(Arena *arena, const Bound *bound);
bool states_parameter(const Bound *bound);
