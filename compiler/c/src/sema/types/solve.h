#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/traits.h"
#include "syntax/node.h"

bool known_bounds_hold(Checker *c, const Node *n, Generics args, AskedBounds asked);
bool wrong_argument(Generics args);
// Whether the arguments hold their bounds, or are asked once each impl is read.
bool require_bounds(Checker *c, const Node *at, Generics args);
void check_type_uses(Checker *c);
bool check_threads(Checker *c, const Node *n, Type type, ThreadMarks marks);
bool builtin_trait(const Bound *goal);
ImplMatch matching_impl(Arena *arena, const Bound *goal);
Selection select_impl(Arena *arena, const Bound *goal);
// [`select_impl`], with what `need` states of the trait's associated types held as well.
Selection select_bound(Arena *arena, const Bound *need);
const Selection *known_solution(const Bound *goal);
bool builtin_overlap(const Implementation *impl);
const char *bound_name(Arena *arena, const Bound *bound);
bool check_requirement(Checker *c, const Node *n, const Bound *bound);
// Whether each argument from the one at `first` on has what its parameter asks, which is told of.
bool satisfies_bounds(Checker *c, const Node *n, Generics args, size_t first);
bool check_arguments(Checker *c, const Node *n, const Function *function, Generics args);
bool check_bounds(Checker *c, const Node *n, const Function *function, Generics args);
bool record_copy(Type type);
// Whether no impl of `Copy` is for the struct or the enum `type`, whatever is still open in it.
bool never_copied(Type type);
