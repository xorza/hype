#include "associated.h"
#include "base/arena.h"
#include "base/intern.h"
#include "instance.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/on_demand.h"
#include "solve.h"
#include "source/text.h"
#include "stated.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type.h"
#include "unify.h"
#include <assert.h>
#include <string.h>

struct Associated {
    Parameter value;
    Bound goal;
    const char *name;
    bool has_bounds;
};

const char *projection_name(const Parameter *p) {
    return p->projection->name;
}
Type projection_owner(const Parameter *p) {
    return p->projection->goal.args.args[0].type;
}

const Node *associated_declaration(const Trait *trait, const char *name) {
    const Item *item = trait->item;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if (n->kind == N_ASSOC_TYPE &&
            equals(spelling(item->module->syntax, token_of(n, R_NAME)), name)) {
            return n;
        }
    }
    return NULL;
}
// Gives `p`, the associated type `type` of what `goal` asks its trait of, the bounds of `own`, the
// one of the trait's `Self`. They are read once, so what is wrong with one is told of once.
static void bounds_as_of_self(Arena *arena, Parameter *p, Type type, const Bound *goal,
                              const Parameter *own) {
    p->unsized = own->unsized;
    p->unread_bound = own->unread_bound;
    p->invalid_bound = own->invalid_bound;
    p->copyable = own->copyable;
    Bound **tail = &p->bounds;
    for (const Bound *b = own->bounds; b; b = b->next) {
        // Each is of the type itself, which is not looked for again.
        Bound others = *b;
        others.args = fresh_arguments(arena, b->args);
        memcpy(others.args.args, b->args.args, b->args.count * sizeof(Argument));
        others.args.args[0].type = unit_type();
        *tail = NEW(arena, Bound, 1);
        **tail = asked_by(arena, &others, goal->args);
        (*tail)->args.args[0].type = type;
        tail = &(*tail)->next;
    }
}
// Which associated type, and of what.
typedef struct {
    const Node *node;
    Generics args;
} ProjectionKey;
static bool projection_has(const void *value, const void *key) {
    const Associated *a = value;
    const ProjectionKey *b = key;
    return a->value.node == b->node && same_arguments(a->goal.args, b->args);
}
static uint64_t projection_hash(const ProjectionKey *key) {
    return pointer_hash(arguments_hash(key->args), key->node);
}
static Type projected_type(const Associated *a) {
    return (Type){.name = a->value.name,
                  .kind = TYPE_PARAM,
                  .data.parameter = &a->value,
                  .open = open_arguments(a->goal.args)};
}
Type project_type(const Bound *goal, const char *name, const Node *node) {
    Trait *trait = goal->trait;
    Module *m = trait->item->module;
    Arena *arena = m->syntax->arena;
    const ProjectionKey key = {.node = node, .args = goal->args};
    const uint64_t hash = projection_hash(&key);
    const Associated *known = interned(&trait->projections, hash, projection_has, &key);
    if (known) {
        return projected_type(known);
    }
    const Type type = goal->args.args[0].type;
    Associated *a = NEW(arena, Associated, 1);
    *a = (Associated){.name = name, .goal = *goal};
    a->goal.stated = (Generics){0};
    a->value = (Parameter){.node = node,
                           .index = SIZE_MAX,
                           .projection = a,
                           .name = COMBINE(arena, type.name, ".", name)};
    intern(arena, &trait->projections, hash, a);
    const Type projected = projected_type(a);
    const ProjectionKey of_self = {.node = node, .args = trait->generics.params[0]->bounds->args};
    const Associated *own =
        interned(&trait->projections, projection_hash(&of_self), projection_has, &of_self);
    if (own && own->has_bounds) {
        bounds_as_of_self(arena, &a->value, projected, goal, &own->value);
        return projected;
    }
    associated_bounds(trait, goal->args, &a->value, node);
    a->has_bounds = true;
    return projected;
}
Association *association_named(const Implementation *impl, const char *name) {
    for (Association *b = impl->associated; b; b = b->next) {
        if (!strcmp(b->name, name)) {
            return b;
        }
    }
    return NULL;
}
Type type_given(const Implementation *impl, const char *name) {
    Association *b = association_named(impl, name);
    return b ? impl_type(impl, b) : unknown_type();
}
const Bound *projection_goal(const Parameter *p) {
    return &p->projection->goal;
}
const Association *projection_binding(const Parameter *p, const Implementation *impl) {
    return association_named(impl, p->projection->name);
}

typedef struct {
    const Trait *trait;
    Generics args;
    const char *name;
    Type found;
} Projected;
static bool projected_has(const void *value, const void *key) {
    const Projected *a = value, *b = key;
    return a->trait == b->trait && !strcmp(a->name, b->name) && same_arguments(a->args, b->args);
}
static Type find_projection(Arena *arena, const Parameter *param, const Bound *asked);
// One that another led to is found once in the walk of the outermost: each may name the next twice.
Type specialize_assoc(Arena *arena, const Parameter *param, Generics args) {
    const Associated *a = param->projection;
    Bound goal = a->goal;
    goal.args = substitute_arguments(arena, args, goal.args);
    if (!inferred(goal.args)) {
        return unknown_type();
    }
    Checked *checked = goal.trait->checked;
    if (!checked->projection_depth) {
        checked->projected = (Interner){0};
        return find_projection(arena, param, &goal);
    }
    Projected key = {.trait = goal.trait, .args = goal.args, .name = a->name};
    const uint64_t hash = hashed(arguments_hash(goal.args), (uint64_t)(uintptr_t)goal.trait);
    const Projected *known = interned(&checked->projected, hash, projected_has, &key);
    if (known) {
        return known->found;
    }
    key.found = find_projection(arena, param, &goal);
    if (!checked->endless_projection) {
        Projected *kept = NEW(arena, Projected, 1);
        *kept = key;
        intern(arena, &checked->projected, hash, kept);
    }
    return key.found;
}
static Type find_projection(Arena *arena, const Parameter *param, const Bound *asked) {
    const Associated *a = param->projection;
    const Bound goal = *asked;
    const Type type = goal.args.args[0].type;
    if (type.kind == INFER_TYPE || unbound_number(type)) {
        return project_type(&goal, a->name, param->node);
    }
    if (builtin_trait(&goal)) {
        return type;
    }
    if (type.kind == DYN_TYPE) {
        const Type stated = stated_type(type, param->node);
        if (stated.kind != UNKNOWN) {
            return stated;
        }
    }
    ImplMatch match = {0};
    if (type.kind == TYPE_PARAM) {
        const Selection selected = select_impl(arena, &goal);
        if (selected.kind == ASSUMED) {
            const Type stated = stated_in(arena, type_parameter(type)->bounds, &goal, param->node);
            return stated.kind == UNKNOWN ? project_type(&goal, a->name, param->node) : stated;
        }
        match.impl = selected.impl;
        match.args = selected.args;
    } else {
        // The header fixes the associated type even when a bound on the impl fails.
        match = matching_impl(arena, &goal);
    }
    Association *b = match.impl ? association_named(match.impl, a->name) : NULL;
    if (!b) {
        // One that the impl lacks is told of there.
        if (!match.impl && open_arguments(goal.args)) {
            return project_type(&goal, a->name, param->node);
        }
        return unknown_type();
    }
    // Impl headers can refer to one another. Stop the whole substitution on
    // reaching the bound, or every field of a tuple starts the same walk again.
    Checked *checked = goal.trait->checked;
    if (checked->endless_projection || checked->projection_depth > SOLVE_DEPTH_MAX ||
        oversized_list(argument_types(match.args))) {
        checked->endless_projection = checked->projection_depth != 0;
        return unknown_type();
    }
    ++checked->projection_depth;
    const Type result = substitute(arena, match.args, impl_type(match.impl, b));
    --checked->projection_depth;
    if (checked->endless_projection) {
        checked->endless_projection = checked->projection_depth != 0;
        return unknown_type();
    }
    return result;
}
