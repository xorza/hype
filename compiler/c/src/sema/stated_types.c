#include "stated_types.h"
#include <assert.h>
#include <string.h>

void stated_elsewhere(Checker *c, const Node *n) {
    check_error(c, n,
                "only an associated type of a `dyn`'s trait is stated, as in `dyn Iterator[Item = "
                "i32]`");
}

typedef struct {
    const Trait *trait;
    const Node *node;
} Declared;

// The traits that one builds on, by whatever way, in the order that they are reached.
typedef struct Reached Reached;
struct Reached {
    const Trait *trait;
    Reached *next;
};
static void reach(Arena *arena, Reached *list, const Trait *trait) {
    while (list->trait != trait) {
        if (!list->next) {
            list->next = NEW(arena, Reached, 1);
            *list->next = (Reached){.trait = trait};
        }
        list = list->next;
    }
}
// What is wrong with a bound is told of where it is read.
static void reach_written(Arena *arena, Reached *list, const Module *m, const Node *bound) {
    if (!bound) {
        return;
    }
    if (bound->kind == N_BINARY) {
        reach_written(arena, list, m, required(bound, R_LHS));
        reach_written(arena, list, m, required(bound, R_RHS));
        return;
    }
    const Node *path = bound->kind == N_BRACKET ? required(bound, R_BASE) : bound;
    const Token *name = path->first;
    if (path->kind == N_FIELD && required(path, R_BASE)->kind == N_NAME) {
        const Item *in = item_named(m, copy_text(arena, spelling(m->syntax, name)));
        if (!in || !in->node || in->node->kind != N_FILE) {
            return;
        }
        name = token_of(path, R_NAME);
        const Item *found = item_named(in->module, copy_text(arena, spelling(m->syntax, name)));
        if (found && found->node && found->node->kind == N_TRAIT) {
            reach(arena, list, found->value.trait);
        }
    } else if (path->kind == N_NAME) {
        const Item *found = item_named(m, copy_text(arena, spelling(m->syntax, name)));
        if (found && found->node && found->node->kind == N_TRAIT) {
            reach(arena, list, found->value.trait);
        }
    }
}

static const Node *declaration(const Trait *trait, Text name) {
    const Item *item = trait->item;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if (n->kind == N_ASSOC_TYPE) {
            const Text own = spelling(item->module->syntax, token_of(n, R_NAME));
            if (own.length == name.length && !memcmp(own.data, name.data, name.length)) {
                return n;
            }
        }
    }
    return NULL;
}
static const char *trait_path(Checker *c, const Trait *trait) {
    return qualified_name(c->arena, c->checked, trait->item->module, trait->item->name);
}
// The associated type named at `at`, of the trait or of one that it builds on.
static Declared declared_named(Checker *c, const Trait *trait, const Token *at) {
    Arena *arena = c->arena;
    const Text name = spelling(c->syntax, at);
    Declared found = {0};
    Reached list = {.trait = trait};
    for (const Reached *r = &list; r; r = r->next) {
        const Node *node = declaration(r->trait, name);
        if (node && found.node) {
            const char *start = combine(
                arena, "`", trait_path(c, trait),
                combine(arena, "` has two associated types `", copy_text(arena, name), "`, of `"));
            const char *traits =
                combine(arena, trait_path(c, found.trait), "` and `", trait_path(c, r->trait));
            diagnose(c->syntax, (Problem){.span = at->span,
                                          .text = combine(arena, start, traits,
                                                          "`, and nothing tells which is meant")});
            return (Declared){0};
        }
        if (node) {
            found = (Declared){.trait = r->trait, .node = node};
        }
        // The header of an `impl` and a bound may hold a `dyn`, and are read before those of every
        // trait are, so its declaration says till then what it builds on.
        if (c->checked->supers_ready) {
            for (const Bound *b = r->trait->supers; b; b = b->next) {
                reach(arena, &list, b->trait);
            }
        } else {
            const Item *item = r->trait->item;
            reach_written(arena, &list, item->module, child(item->node, R_BOUNDS));
        }
    }
    if (!found.node) {
        const char *start = combine(arena, "`", trait_path(c, trait), "` has no associated type `");
        diagnose(c->syntax, (Problem){.span = at->span,
                                      .text = combine(arena, start, copy_text(arena, name),
                                                      "`, and builds on no trait that has one")});
    }
    return found;
}

// Whether the item of `a` is declared before that of `b`: by packages, modules, and then places.
static bool declared_before(const Checked *checked, Declared a, Declared b) {
    const Module *one = a.trait->item->module, *other = b.trait->item->module;
    if (one == other) {
        return a.node->first < b.node->first;
    }
    for (const Package *p = checked->program->first; p; p = p->following) {
        for (const Module *m = p->modules; m; m = m->next) {
            if (m == one || m == other) {
                return m == one;
            }
        }
    }
    return false;
}

typedef struct {
    Declared declared;
    Type type;
    const Token *at;
} Stated;

// `args` with room for so many behind them.
static Generics with_room(Arena *arena, Generics args, size_t more) {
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

bool read_stated(Checker *c, const Node *n, Bound *bound) {
    const Node *list = n->kind == N_BRACKET ? child(n, R_ARGS) : NULL;
    size_t written = 0;
    for (const Node *arg = list; arg; arg = arg->next) {
        written += arg->kind == N_STATED_TYPE;
    }
    if (!written) {
        return true;
    }
    Stated *all = NEW(c->arena, Stated, written);
    size_t count = 0;
    bool valid = true;
    for (const Node *arg = list; arg; arg = arg->next) {
        if (arg->kind != N_STATED_TYPE) {
            continue;
        }
        const bool outer = c->indirect;
        c->indirect = true;
        const Type type = type_expression(c, required(arg, R_VALUE));
        c->indirect = outer;
        const Token *at = token_of(arg, R_NAME);
        const Declared declared = declared_named(c, bound->trait, at);
        if (!declared.node) {
            valid = false;
            continue;
        }
        const Token *before = NULL;
        size_t place = 0;
        for (size_t i = 0; i < count; ++i) {
            if (all[i].declared.node == declared.node) {
                before = all[i].at;
            }
            place += declared_before(c->checked, all[i].declared, declared);
        }
        if (before) {
            const char *name = copy_text(c->arena, spelling(c->syntax, at));
            diagnose(c->syntax, (Problem){.span = at->span,
                                          .text = combine(c->arena, "the associated type `", name,
                                                          "` is stated already"),
                                          .note_file = &c->syntax->file,
                                          .note_span = before->span,
                                          .note = "stated here"});
            valid = false;
            continue;
        }
        valid = valid && type.kind != UNKNOWN;
        memmove(all + place + 1, all + place, (count - place) * sizeof(*all));
        all[place] = (Stated){.declared = declared, .type = type, .at = at};
        ++count;
    }
    if (!valid) {
        return false;
    }
    const size_t own = bound->args.count;
    bound->args = with_room(c->arena, bound->args, count);
    Parameter *params = NEW(c->arena, Parameter, count);
    for (size_t i = 0; i < count; ++i) {
        params[i] = (Parameter){.name = copy_text(c->arena, spelling(c->syntax, all[i].at)),
                                .node = all[i].declared.node,
                                .index = SIZE_MAX};
        bound->args.params[own + i] = &params[i];
        bound->args.args[own + i] = (Argument){.type = all[i].type};
    }
    return true;
}

static bool declares(const Trait *trait, const Node *node) {
    for (const Node *n = child(trait->item->node, R_ITEMS); n; n = n->next) {
        if (n == node) {
            return true;
        }
    }
    return false;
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
Type stated_type(Type object, const Node *node) {
    const Generics args = object_bound(object)->args;
    for (size_t i = args.count; i && is_stated(args.params[i - 1]); --i) {
        if (args.params[i - 1]->node == node) {
            return args.args[i - 1].type;
        }
    }
    return (Type){.name = "?"};
}

typedef struct StatedUse StatedUse;
struct StatedUse {
    const Node *at;
    Module *module;
    Type object;
    StatedUse *next;
};
static void hold(Checker *c, const Node *n, Type object) {
    for (const Node *arg = child(n, R_ARGS); arg; arg = arg->next) {
        if (arg->kind != N_STATED_TYPE) {
            continue;
        }
        const Text name = spelling(c->syntax, token_of(arg, R_NAME));
        for (const Bound *b = object_bound(object); b; b = b->next) {
            const Node *node = declaration(b->trait, name);
            if (node) {
                Bound of = goal_for(c->arena, b->trait, object);
                for (size_t i = 1; i < of.args.count; ++i) {
                    of.args.args[i] = b->args.args[i];
                }
                const Type type = stated_type(object, node);
                (void)hold_association(c, &of, type, node, arg);
                refuse_must_close(c, type, arg);
            }
        }
    }
}
void hold_stated(Checker *c, const Node *n, Type object) {
    const Generics args = object_bound(object)->args;
    if (!is_stated(args.params[args.count - 1])) {
        return;
    }
    if (c->checked->headers_ready) {
        hold(c, n, object);
        return;
    }
    // A type can state another before the impls of what it is held to have been read.
    StatedUse *use = NEW(c->arena, StatedUse, 1);
    *use = (StatedUse){
        .at = n, .module = c->module, .object = object, .next = c->checked->stated_uses};
    c->checked->stated_uses = use;
}
void check_stated_uses(Checker *c) {
    Checker use = {.arena = c->arena, .checked = c->checked};
    for (const StatedUse *p = c->checked->stated_uses; p; p = p->next) {
        use.module = p->module;
        use.syntax = p->module->syntax;
        hold(&use, p->at, p->object);
    }
    c->checked->stated_uses = NULL;
}
