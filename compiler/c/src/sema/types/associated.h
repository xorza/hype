#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/node.h"

// What `impl` gives for the associated type `name`, unknown where it lacks it, which is told there.
Type type_given(const Implementation *impl, const char *name);
const char *projection_name(const Parameter *p);
Type projection_owner(const Parameter *p);
Type project_type(const Bound *goal, const char *name, const Node *node);
const Bound *projection_goal(const Parameter *p);
const Association *projection_binding(const Parameter *p, const Implementation *impl);
Type specialize_assoc(Arena *arena, const Parameter *param, Generics args);

const Node *associated_declaration(const Trait *trait, const char *name);
Association *association_named(const Implementation *impl, const char *name);
