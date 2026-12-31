#include "associated_regions.h"
#include "associated.h"
#include "base/arena.h"
#include "instance.h"
#include "regions.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/traits.h"
#include "solve.h"
#include "type.h"

typedef struct {
    Arena *arena;
    SourceRegion first, *last;
} Sources;

static void include_region(Sources *set, const Parameter *p, size_t position) {
    if (set->last) {
        for (const SourceRegion *it = &set->first; it; it = it->next) {
            if (it->parameter == p && it->position == position) {
                return;
            }
        }
        set->last->next = NEW(set->arena, SourceRegion, 1);
        set->last = set->last->next;
    } else {
        set->last = &set->first;
    }
    *set->last = (SourceRegion){.parameter = p, .position = position};
}

// The region of what no impl gives. An iterator is made one by itself, so its `IntoIter` has its
// own; any other may be of each that the goal names.
static SourceRegion without_impl(Arena *arena, SourceRegion source, Generics args) {
    Sources set = {.arena = arena, .first = {.position = SIZE_MAX}};
    const Generics goal = projection_goal(source.parameter)->args;
    for (size_t i = 0; i < goal.count; ++i) {
        const Parameter *p = parameter_if_any(goal.args[i].type);
        const Argument *arg = p ? argument_for(args, p) : NULL;
        if (!arg) {
            continue;
        }
        if (!i && same_type(arg->type, source.associated)) {
            return (SourceRegion){.parameter = p, .position = source.position};
        }
        const size_t count = region_count(arg->type);
        for (size_t j = 0; j < count; ++j) {
            include_region(&set, p, j);
        }
    }
    return set.first;
}

// The region of what the trait of `object` states for the associated type `param`, or one that it
// builds on: of none where two state another.
static SourceRegion through_bound(const Parameter *param, SourceRegion source,
                                  const Parameter *owner, const Bound *object) {
    const Argument *stated = NULL;
    for (const Bound *s = object->trait->supers; s; s = s->next) {
        for (size_t i = 0; i < s->stated.count; ++i) {
            if (s->stated.params[i]->node == param->node) {
                if (stated && !same_type(stated->type, s->stated.args[i].type)) {
                    return (SourceRegion){0};
                }
                stated = &s->stated.args[i];
            }
        }
    }
    if (!stated) {
        return (SourceRegion){0};
    }
    const SourceRegion of = declared_region(stated->type, source.associated, source.position);
    const Generics own = object->trait->generics;
    // After the object's own.
    size_t position = of.position + 1;
    for (size_t i = 1; i < own.count; ++i) {
        if (own.params[i] == of.parameter) {
            return (SourceRegion){.parameter = owner, .position = position};
        }
        position += region_count(object->args.args[i].type);
    }
    return (SourceRegion){0};
}

// The region of what a `dyn` states for the associated type `param`, where `args` give one for what
// that is of.
static SourceRegion through_object(SourceRegion source, Generics args) {
    const Parameter *param = source.parameter;
    const Parameter *owner = parameter_if_any(projection_owner(param));
    const Argument *of = argument_for(args, owner);
    if (!of || of->type.kind != DYN_TYPE) {
        return (SourceRegion){0};
    }
    // After the object's own.
    size_t position = source.position + 1;
    const Generics parts = trait_arguments(object_bound(of->type));
    for (size_t i = 0; i < parts.count; ++i) {
        if (parts.params[i]->node == param->node) {
            return (SourceRegion){.parameter = owner, .position = position};
        }
        position += region_count(parts.args[i].type);
    }
    return through_bound(param, source, owner, object_bound(of->type));
}

static bool match_projection(Arena *arena, const Parameter *param, Generics args,
                             Selection *match) {
    Bound goal = *projection_goal(param);
    const Generics pattern = goal.args;
    goal.args = fresh_arguments(arena, pattern);
    for (size_t i = 0; i < pattern.count; ++i) {
        const Argument arg = pattern.args[i];
        const Parameter *p = arg.symbol ? arg.symbol : parameter_if_any(arg.type);
        if (!p || (!arg.symbol && arg.type.kind != TYPE_PARAM)) {
            return false;
        }
        const Argument *actual = argument_for(args, p);
        if (!actual) {
            return false;
        }
        goal.args.args[i] = *actual;
    }
    const Selection *selected = known_solution(&goal);
    if (selected && selected->impl) {
        *match = *selected;
        return true;
    }
    for (const Implementation *impl = goal.trait->impls; impl; impl = impl->next) {
        if (same_arguments(impl->header.args, goal.args)) {
            *match = (Selection){.impl = impl, .args = impl->generics};
            return true;
        }
    }
    return false;
}

// Each reference written by an impl may come from any reference its header
// writes. A substituted parameter instead keeps the position in its argument.
static SourceRegion map_at(Arena *arena, SourceRegion source, Generics args, size_t depth) {
    const Parameter *param = source.parameter;
    if (!param || !param->projection) {
        return source;
    }
    const SourceRegion stated = through_object(source, args);
    if (stated.parameter) {
        return stated;
    }
    enum { PROJECTIONS_MAX = 32 };
    Selection match = {0};
    if (depth == PROJECTIONS_MAX || !match_projection(arena, param, args, &match)) {
        return without_impl(arena, source, args);
    }
    const Association *binding = projection_binding(param, match.impl);
    if (!binding) {
        return without_impl(arena, source, args);
    }
    const SourceRegion part =
        declared_region(binding->given.type, source.associated, source.position);
    const SourceRegion value = map_at(arena, part, match.args, depth + 1);
    const Generics header = match.impl->header.args;
    const Generics goal = projection_goal(param)->args;
    Sources set = {.arena = arena, .first = {.position = SIZE_MAX}};
    for (size_t i = 0; i < header.count; ++i) {
        const Parameter *p = parameter_if_any(goal.args[i].type);
        if (!p) {
            continue;
        }
        const Argument *arg = argument_for(args, p);
        if (!arg) {
            continue;
        }
        const size_t count = region_count(arg->type);
        for (size_t j = 0; j < count; ++j) {
            const SourceRegion input = declared_region(header.args[i].type, arg->type, j);
            for (const SourceRegion *out = &value; out; out = out->next) {
                if (input.parameter == out->parameter && input.position == out->position) {
                    include_region(&set, p, j);
                    break;
                }
            }
        }
    }
    return set.first;
}
SourceRegion mapped_region(Arena *arena, SourceRegion source, Generics args) {
    return map_at(arena, source, args, 0);
}
