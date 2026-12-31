#include "stated.h"
#include "associated.h"
#include "base/arena.h"
#include "instance.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/node.h"
#include "unify.h"
#include <assert.h>

static bool declares(const Trait *trait, const Node *node) {
    for (const Node *n = child(trait->item->node, R_ITEMS); n; n = n->next) {
        if (n == node) {
            return true;
        }
    }
    return false;
}

// `args` with room for so many behind them.
Generics with_room(Arena *arena, Generics args, size_t more) {
    const size_t count = args.count + more;
    const Generics out = {.params = (Parameter **)NEW(arena, Parameter *, count),
                          .args = NEW(arena, Argument, count),
                          .count = count};
    for (size_t i = 0; i < args.count; ++i) {
        out.params[i] = args.params[i];
        out.args[i] = args.args[i];
    }
    return out;
}

const Argument *argument_of(Generics stated, const Node *node) {
    for (size_t i = 0; i < stated.count; ++i) {
        if (stated.params[i]->node == node) {
            return &stated.args[i];
        }
    }
    return NULL;
}

Bound asked_by(Arena *arena, const Bound *bound, Generics args) {
    Bound asked = *bound;
    asked.next = NULL;
    asked.args = substitute_arguments(arena, args, bound->args);
    if (bound->stated.count) {
        asked.stated = substitute_arguments(arena, args, bound->stated);
    }
    return asked;
}

Bound behind_object(Arena *arena, const Bound *bound) {
    Bound object = *bound;
    object.args = with_room(arena, bound->args, bound->stated.count);
    for (size_t i = 0; i < bound->stated.count; ++i) {
        object.args.params[bound->args.count + i] = bound->stated.params[i];
        object.args.args[bound->args.count + i] = bound->stated.args[i];
    }
    object.stated = (Generics){0};
    return object;
}

// Whether `goal` asks the trait of `bound`, or one that it builds on, with the same arguments.
static bool covers(Arena *arena, const Bound *bound, const Bound *goal) {
    if (bound->trait == goal->trait && same_arguments(bound->args, goal->args)) {
        return true;
    }
    for (const Bound *s = bound->trait->supers; s; s = s->next) {
        if (s->trait == goal->trait &&
            same_arguments(substitute_arguments(arena, bound->args, s->args), goal->args)) {
            return true;
        }
    }
    return false;
}

Type stated_in(Arena *arena, const Bound *bounds, const Bound *goal, const Node *node) {
    for (const Bound *b = bounds; b; b = b->next) {
        const Argument *stated = argument_of(b->stated, node);
        if (stated && covers(arena, b, goal)) {
            return stated->type;
        }
    }
    return unknown_type();
}

const Bound *next_giving(const Bound *from, const Parameter *item) {
    while (from && !declares(from->trait, item->node)) {
        from = from->next;
    }
    return from;
}

Type associated_of(Arena *arena, const Bound *need, const Bound *giving, const Parameter *item) {
    const Type own =
        project_type(giving->trait->generics.params[0]->bounds, item->name, item->node);
    const Generics args = substitute_arguments(arena, need->args, giving->args);
    return resolve_type(arena, substitute(arena, args, own));
}

StatedOther stated_other(Arena *arena, const Bound *need) {
    for (size_t i = 0; i < need->stated.count; ++i) {
        const Parameter *item = need->stated.params[i];
        const Bound *s = next_giving(need->trait->generics.params[0]->bounds, item);
        for (; s; s = next_giving(s->next, item)) {
            const Type found = associated_of(arena, need, s, item);
            const Type stated = resolve_type(arena, need->stated.args[i].type);
            if (stated.kind != UNKNOWN && found.kind != UNKNOWN && !unresolved_projection(found) &&
                !equate(arena, stated, found)) {
                return (StatedOther){.name = item->name,
                                     .owner = need->args.args[0].type,
                                     .stated = resolve_type(arena, stated),
                                     .found = resolve_type(arena, found)};
            }
        }
    }
    return (StatedOther){0};
}

void inherit_stated(Arena *arena, Bound *bound, const Bound *object) {
    const Generics from = object->args;
    const size_t own = bound->args.count, first = object->trait->generics.count;
    if (from.count == first) {
        return;
    }
    Generics args = with_room(arena, bound->args, from.count - first);
    args.count = own;
    for (size_t i = first; i < from.count; ++i) {
        bool has = declares(bound->trait, from.params[i]->node);
        for (const Bound *s = bound->trait->supers; s && !has; s = s->next) {
            has = declares(s->trait, from.params[i]->node);
        }
        if (has) {
            args.params[args.count] = from.params[i];
            args.args[args.count++] = from.args[i];
        }
    }
    bound->args = args;
}

bool is_stated(const Parameter *p) {
    return p->node->kind == N_ASSOC_TYPE;
}

Generics own_arguments(const Bound *bound) {
    Generics args = bound->args;
    args.count = bound->trait->generics.count;
    assert(args.count <= bound->args.count);
    return args;
}

bool same_stated(Generics a, Generics b) {
    if (a.count != b.count) {
        return false;
    }
    for (size_t i = a.count; i && is_stated(a.params[i - 1]); --i) {
        if (a.params[i - 1]->node != b.params[i - 1]->node) {
            return false;
        }
    }
    return true;
}

// What a bound of the trait of `object`, or of one that it builds on, states for `node`.
Type stated_by_trait(Type object, const Node *node) {
    for (const Bound *b = object_bound(object); b; b = b->next) {
        for (const Bound *s = b->trait->supers; s; s = s->next) {
            const Argument *stated = s->inherited ? NULL : argument_of(s->stated, node);
            if (stated) {
                Arena *arena = b->trait->item->module->syntax->arena;
                return substitute(arena, own_arguments(b), stated->type);
            }
        }
    }
    return unknown_type();
}

Type stated_type(Type object, const Node *node) {
    const Generics args = object_bound(object)->args;
    for (size_t i = args.count; i && is_stated(args.params[i - 1]); --i) {
        if (args.params[i - 1]->node == node) {
            return args.args[i - 1].type;
        }
    }
    return stated_by_trait(object, node);
}
