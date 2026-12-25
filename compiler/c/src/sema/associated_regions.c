#include "instance.h"
#include "regions.h"
#include "traits.h"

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

static SourceRegion every_region(Arena *arena, Generics args) {
    Sources set = {.arena = arena, .first = {.position = SIZE_MAX}};
    for (size_t i = 0; i < args.count; ++i) {
        const size_t count = region_count(args.args[i].type);
        for (size_t j = 0; j < count; ++j) {
            include_region(&set, args.params[i], j);
        }
    }
    return set.first;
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
    enum { PROJECTIONS_MAX = 32 };
    Selection match = {0};
    if (depth == PROJECTIONS_MAX || !match_projection(arena, param, args, &match)) {
        return every_region(arena, args);
    }
    const Association *binding = projection_binding(param, match.impl);
    if (!binding || binding->type.kind == UNKNOWN) {
        return every_region(arena, args);
    }
    const SourceRegion part = declared_region(binding->type, source.associated, source.position);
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
