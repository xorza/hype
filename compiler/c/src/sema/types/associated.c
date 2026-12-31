#include "associated.h"
#include "base/arena.h"
#include "base/intern.h"
#include "instance.h"
#include "layout.h"
#include "named_values.h"
#include "sema/check/circle.h"
#include "sema/check/expr.h"
#include "sema/check/inference.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/context.h"
#include "sema/resolve/record.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/stated_types.h"
#include "sema/resolve/traits.h"
#include "sema/resolve/type_read.h"
#include "solve.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type.h"
#include "variance.h"
#include <assert.h>
#include <string.h>

struct Associated {
    Parameter value;
    Bound goal;
    const char *name;
    Associated *next;
    bool has_bounds;
};

const char *projection_name(const Parameter *p) {
    return p->projection->name;
}
Type projection_owner(const Parameter *p) {
    return p->projection->goal.args.args[0].type;
}

static const Node *declaration(const Trait *trait, const char *name) {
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
Type project_type(const Bound *goal, const char *name, const Node *node) {
    Trait *trait = goal->trait;
    Module *m = trait->item->module;
    Arena *arena = m->syntax->arena;
    const Bound *of_self = trait->generics.params[0]->bounds;
    const Associated *own = NULL;
    for (const Associated *a = trait->projections; a; a = a->next) {
        if (a->has_bounds && a->value.node == node && same_arguments(a->goal.args, of_self->args)) {
            own = a;
        }
        if (a->value.node == node && same_arguments(a->goal.args, goal->args)) {
            return (Type){.name = a->value.name,
                          .kind = TYPE_PARAM,
                          .data.parameter = &a->value,
                          .open = open_arguments(a->goal.args)};
        }
    }
    const Type type = goal->args.args[0].type;
    Associated *a = NEW(arena, Associated, 1);
    *a = (Associated){.name = name, .goal = *goal, .next = trait->projections};
    a->goal.stated = (Generics){0};
    a->value = (Parameter){.node = node,
                           .index = SIZE_MAX,
                           .projection = a,
                           .name = combine(arena, type.name, ".", name)};
    trait->projections = a;
    const Type projected = {.name = a->value.name,
                            .kind = TYPE_PARAM,
                            .data.parameter = &a->value,
                            .open = open_arguments(a->goal.args)};
    if (own) {
        bounds_as_of_self(arena, &a->value, projected, goal, &own->value);
        return projected;
    }
    Checker c = item_context(trait->checked, m, goal->args,
                             (Reading){.exposure = tag_of(trait->item->node, R_VISIBILITY)});
    associated_bounds(&c, &a->value, node);
    a->has_bounds = true;
    return projected;
}
static Association *binding(const Implementation *impl, const char *name) {
    for (Association *b = impl->associated; b; b = b->next) {
        if (!strcmp(b->name, name)) {
            return b;
        }
    }
    return NULL;
}
Type type_given(const Implementation *impl, const char *name) {
    Association *b = binding(impl, name);
    return b ? impl_type(impl, b) : unknown_type();
}
const Bound *projection_goal(const Parameter *p) {
    return &p->projection->goal;
}
const Association *projection_binding(const Parameter *p, const Implementation *impl) {
    return binding(impl, p->projection->name);
}
Type impl_type(const Implementation *impl, Association *assoc) {
    KeptType *kept = &assoc->given;
    Checked *checked = impl->header.trait->checked;
    if (kept->running) {
        type_cycle(checked, kept->running);
        return unknown_type();
    }
    if (!kept->is_read) {
        Module *m = impl->module;
        Arena *arena = m->syntax->arena;
        arena_keep(arena);
        kept->name = assoc->name;
        kept->module = m;
        kept->at = token_of(assoc->node, R_NAME)->span;
        Function owner = {.owner = impl->header.args.args[0].type,
                          .implementation = impl,
                          .module = m,
                          .package = m->scope->package};
        const Tag outer = tag_of(impl->header.trait->item->node, R_VISIBILITY);
        Checker c = item_context(checked, m, impl->generics,
                                 (Reading){.exposure = exposure_of_args(impl->header.args, outer)});
        c.function = &owner;
        c.kept = &kept->names;
        read_kept(&c, kept, required(assoc->node, R_TY), type_expression);
    }
    return settle_kept(checked, kept);
}
bool hold_association(Checker *c, const Bound *of, Type type, const Node *decl, const Node *at) {
    const Module *m = of->trait->item->module;
    const char *name = token_text(m->syntax, token_of(decl, R_NAME));
    const Type stated = project_type(of, name, decl);
    if (unsized(type) && !type_parameter(stated)->unsized) {
        const char *start = combine(c->arena, "`", type.name, "` has no size of its own, and `");
        diagnose(c->syntax,
                 (Problem){.span = token_of(at, R_NAME)->span,
                           .note_file = &m->syntax->file,
                           .note_span = token_of(decl, R_NAME)->span,
                           .note = "declared here",
                           .text = combine(
                               c->arena, start, name,
                               "` is no such type: one that may be is declared `@unsized type`")});
    }
    bool valid = true;
    for (const Bound *b = type_parameter(stated)->bounds; b; b = b->next) {
        if (!b->inherited) {
            Bound need = asked_by(c->arena, b, (Generics){0});
            need.args.args[0].type = type;
            if (!check_requirement(c, at, &need)) {
                valid = false;
            }
        }
    }
    return valid;
}
void refuse_must_close(Checker *c, Type type, const Node *at) {
    if (must_close(type)) {
        const Token *name = token_of(at, R_NAME);
        const char *prefix = combine(c->arena, "`", token_text(c->syntax, name), "` is `");
        diagnose(c->syntax,
                 (Problem){.span = name->span,
                           .text = combine(c->arena, prefix, type.name,
                                           "`, which is must-close, and a body generic over the "
                                           "trait may drop it")});
    }
}
void check_association(Checker *c, const Implementation *impl, Association *assoc,
                       const Node *decl) {
    if (assoc->given.type.kind == UNKNOWN) {
        return;
    }
    assoc->meets_bounds = hold_association(c, &impl->header, assoc->given.type, decl, assoc->node);
    const Bound *general = impl->header.trait->generics.params[0]->bounds;
    assoc->declared_bounds = type_parameter(project_type(general, assoc->name, decl))->bounds;
}
// Whether `path`, an associated type, stands in a header or a bound, which name none.
static bool refused_in_header(Checker *c, const Node *path) {
    if (c->kept) {
        c->kept->associated = path;
    } else if (c->reading_header) {
        check_error(c, path,
                    "the header of an `impl` and a bound name no associated type, as they are "
                    "read before what gives one");
    }
    return c->reading_header;
}
Type associated_type(Checker *c, Type base, const Node *path) {
    const Token *at = token_of(path, R_NAME);
    const char *name = token_text(c->syntax, at);
    const bool self =
        required(path, R_BASE)->kind == N_NAME && equals(spelling(c->syntax, path->first), "Self");
    const Function *f = c->function;
    if (f && f->enclosing) {
        f = f->enclosing;
    }
    if (self && f && f->origin) {
        // A reflected body still names its trait's associated types through Self.
        assert(!f->origin->origin);
        Checker original = *c;
        original.function = f->origin;
        original.generics = f->origin->generics;
        const Type pattern = associated_type(&original, f->origin->owner, path);
        return substitute(c->arena, f->generics, pattern);
    }
    if (self && f && f->implementation) {
        if (refused_in_header(c, path)) {
            return unknown_type();
        }
        const Implementation *impl = f->implementation;
        Association *a = binding(impl, name);
        if (a) {
            const Type given = impl_type(impl, a);
            see_brought(c, given);
            return given;
        }
        if (declaration(impl->header.trait, name)) {
            return unknown_type();
        }
    } else if (base.kind == TYPE_PARAM) {
        if (refused_in_header(c, path)) {
            return unknown_type();
        }
        if (type_parameter(base)->invalid_bound) {
            return unknown_type();
        }
        const Bound *found = NULL;
        const Node *node = NULL;
        for (const Bound *b = bounds_of(c, base); b; b = b->next) {
            const Node *item = declaration(b->trait, name);
            // One that states other types beside is no other trait.
            if (item &&
                !(found && found->trait == b->trait && same_arguments(found->args, b->args))) {
                if (found) {
                    const char *start = combine(c->arena, "two bounds of `", base.name,
                                                "` have an associated type `");
                    const char *traits = combine(c->arena, bound_name(c->arena, found), "` and `",
                                                 bound_name(c->arena, b));
                    const char *prefix = combine(c->arena, start, name, "`, `");
                    diagnose(c->syntax,
                             (Problem){.span = at->span,
                                       .text = combine(c->arena, prefix, traits,
                                                       "`, and nothing tells which is meant")});
                    return unknown_type();
                }
                found = b;
                node = item;
            }
        }
        if (found) {
            if (found->trait->lang == LI_INTO_ITERATOR &&
                select_impl(c->arena, found).kind == BUILT_IN) {
                return base;
            }
            const Type stated = stated_in(c->arena, bounds_of(c, base), found, node);
            return stated.kind == UNKNOWN ? project_type(found, name, node) : stated;
        }
    } else {
        check_error(c, path,
                    "an associated type is named after a type parameter, or after `Self` in a "
                    "trait or an impl of one: the type that this stands for is written itself");
        return unknown_type();
    }
    const char *prefix = combine(c->arena, "`", base.name, "` has no associated type `");
    diagnose(c->syntax, (Problem){.span = at->span,
                                  .text = combine(c->arena, prefix, name, "` of its bounds")});
    return unknown_type();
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
    if (builtin_trait(&goal) ||
        (goal.trait->lang == LI_INTO_ITERATOR && select_impl(arena, &goal).kind == BUILT_IN)) {
        if (goal.trait->lang == LI_PARSE) {
            const Item *item = goal.trait->checked->lang.items[LI_PARSE_ERROR];
            if (!item) {
                return unknown_type();
            }
            Checker c = {.checked = goal.trait->checked,
                         .arena = arena,
                         .module = item->module,
                         .syntax = item->module->syntax};
            return declared_type(&c, item);
        }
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
    Association *b = match.impl ? binding(match.impl, a->name) : NULL;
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
