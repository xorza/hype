#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

void check_association(Checker *c, const Implementation *impl, Association *assoc,
                       const Node *decl);
Type impl_type(const Implementation *impl, Association *assoc);
// What `impl` gives for the associated type `name`, unknown where it lacks it, which is told there.
Type type_given(const Implementation *impl, const char *name);
// Holds `type`, which is given at `at` for the associated type that `decl` declares, to what the
// trait of `of` says of it.
bool hold_association(Checker *c, const Bound *of, Type type, const Node *decl, const Node *at);
void refuse_must_close(Checker *c, Type type, const Node *at);
const char *projection_name(const Parameter *p);
Type projection_owner(const Parameter *p);
Type project_type(const Bound *goal, const char *name, const Node *node);
const Bound *projection_goal(const Parameter *p);
const Association *projection_binding(const Parameter *p, const Implementation *impl);
Type associated_type(Checker *c, Type base, const Node *path);
Type specialize_assoc(Arena *arena, const Parameter *param, Generics args);
