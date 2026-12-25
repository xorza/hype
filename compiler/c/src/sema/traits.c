#include "traits.h"
#include "effects.h"
#include "instance.h"
#include <assert.h>
#include <string.h>

Bound goal_for(Arena *arena, Trait *trait, Type owner) {
    Generics args = fresh_arguments(arena, trait->generics);
    args.args[0].type = owner;
    return (Bound){.trait = trait, .args = args};
}
static const char *name_at(Checker *c, const Token *at) {
    return copy_text(c->arena, spelling(c->syntax, at));
}
static bool mark_named(const Syntax *s, const Node *attr, const char *name) {
    const Node *value = required(attr, R_VALUE);
    return value->kind == N_NAME && equals(spelling(s, value->first), name);
}
static void unsafe_item(Checker *c, const Node *node, const Token *at) {
    if (tag_of(node, R_SAFETY) == V_UNSAFE && !c->module->scope->package->manifest.unsafe_code) {
        diagnose(c->syntax, (Problem){.span = at->span,
                                      .text = "this package does not allow unsafe code: its "
                                              "manifest has no `unsafe = true`"});
    }
}
bool derive_marker(const Syntax *s, const Node *attr) {
    const Node *value = required(attr, R_VALUE);
    return value->kind == N_CALL && required(value, R_CALLEE)->kind == N_NAME &&
           equals(spelling(s, value->first), "derive");
}
Trait *declare_trait(Arena *arena, const Item *item, Lang kind) {
    Trait *trait = NEW(arena, Trait, 1);
    *trait = (Trait){.item = item, .lang = kind};
    return trait;
}
void define_trait(Checker *c, Item *item) {
    Trait *trait = item->value.trait;
    trait->checked = c->checked;
    const Node *n = item->node;
    if (n->kind == N_EFFECT) {
        trait->order = c->checked->effect_count++;
        for (const Node *method = child(n, R_ITEMS); method; method = method->next) {
            const Node *p = child(method, R_PARAMS);
            const Node *type = p ? child(p, R_TY) : NULL;
            if (type && type->kind == N_UNARY && tag_of(type, R_OP) == V_REF_MUT) {
                trait->exclusive = true;
            }
        }
    } else {
        unsafe_item(c, n, item->at);
    }
    Parameter *self = NEW(c->arena, Parameter, 1);
    *self = (Parameter){.name = "Self", .node = n};
    for (const Node *attr = child(n, R_ATTRIBUTES); attr; attr = attr->next) {
        if (mark_named(c->syntax, attr, "unsized")) {
            self->unsized = true;
        } else if (mark_named(c->syntax, attr, "must_close")) {
            self->must_close = true;
        } else if (!lang_marker(c->syntax, attr) && !deprecated_marker(c->syntax, attr) &&
                   !speed_hint(c->syntax, attr)) {
            check_error(c, attr,
                        "no such marker stands here: a program's own is of a field, a variant, a "
                        "type or a function");
        }
    }
    Generics outer = {.params = (Parameter **)NEW(c->arena, Parameter *, 1),
                      .args = NEW(c->arena, Argument, 1),
                      .count = 1};
    outer.params[0] = self;
    outer.args[0] = (Argument){.type = {.kind = TYPE_PARAM, .name = "Self", .parameter = self}};
    trait->generics = parameters(c, outer, n);
    self->bounds = NEW(c->arena, Bound, 1);
    *self->bounds = (Bound){.trait = trait, .args = trait->generics, .at = n, .module = c->module};
}
static const Node *base_of(const Node *n) {
    return n->kind == N_BRACKET ? required(n, R_BASE) : n;
}
static Trait *trait_at(Checker *c, const Node *n) {
    const Node *name = base_of(n);
    if (name->kind != N_NAME && name->kind != N_FIELD) {
        check_error(c, n, "expected a trait or an effect");
        return NULL;
    }
    const Item *item = lookup_item(c->module, name);
    if (!item || !item->node) {
        return NULL;
    }
    if (item->node->kind != N_TRAIT && item->node->kind != N_EFFECT) {
        check_error(c, n, "expected a trait or an effect");
        return NULL;
    }
    check_exposure(c->module, name->last, c->exposure, item);
    return item->value.trait;
}
Type thread_type(Arena *arena, Type type, ThreadMarks marks) {
    if (marks != LOCAL_ONLY && type.kind != UNKNOWN) {
        type.threads = marks;
        type.name =
            combine(arena, type.name, (marks == CAN_SEND || marks == BOTH_MARKS) ? " + Send" : "",
                    (marks == CAN_SHARE || marks == BOTH_MARKS) ? " + Sync" : "");
    }
    return type;
}
ThreadMarks thread_marks(Checker *c, const Node *n) {
    unsigned marks = 0;
    for (const Node *a = child(n, R_MARKS); a; a = a->next) {
        Trait *trait = trait_at(c, a);
        if (!trait) {
            continue;
        }
        if (trait->lang == LI_SEND) {
            marks |= (unsigned)CAN_SEND;
        } else if (trait->lang == LI_SYNC) {
            marks |= (unsigned)CAN_SHARE;
        } else {
            check_error(c, a, "a `fn` or a `dyn` type ends with `+ Send` and `+ Sync` alone");
        }
    }
    return (ThreadMarks)marks;
}
static Bound read_bound(Checker *c, Type self, const Node *n) {
    Trait *trait = trait_at(c, n);
    if (!trait) {
        return (Bound){0};
    }
    const size_t needed = trait->generics.count - 1;
    const size_t written = n->kind == N_BRACKET ? node_count(child(n, R_ARGS)) : 0;
    if (written != needed) {
        wrong_generic_count(c, n, trait->item->name, needed, needed, written);
        return (Bound){0};
    }
    Generics args = fresh_arguments(c->arena, trait->generics);
    args.args[0].type = self;
    if (!read_arguments(c, n, trait->item->name, args, 1, needed)) {
        return (Bound){0};
    }
    return (Bound){.trait = trait, .args = args, .at = n, .module = c->module};
}
static void append_bound(Arena *arena, Parameter *p, Bound value) {
    Bound **tail = &p->bounds;
    while (*tail) {
        if ((*tail)->trait == value.trait && same_arguments((*tail)->args, value.args)) {
            return;
        }
        tail = &(*tail)->next;
    }
    *tail = NEW(arena, Bound, 1);
    **tail = value;
    (*tail)->next = NULL;
    if (value.trait->lang == LI_COPY) {
        p->copyable = true;
    }
}
const Bound *bounds_of(Checker *c, Type type) {
    Bound *found = NULL;
    if (type.kind == TYPE_PARAM) {
        found = type.parameter->bounds;
    } else if (c->function && c->function->origin) {
        Parameter held = {0};
        for (size_t i = 0; i < c->generics.count; ++i) {
            if (!same_type(c->generics.args[i].type, type)) {
                continue;
            }
            for (const Bound *b = c->generics.params[i]->bounds; b; b = b->next) {
                Bound bound = *b;
                bound.args = substitute_arguments(c->arena, c->generics, b->args);
                append_bound(c->arena, &held, bound);
            }
        }
        found = held.bounds;
    }
    bool iter = false;
    for (const Bound *b = found; b; b = b->next) {
        if (b->trait->lang == LI_INTO_ITERATOR) {
            return found;
        }
        if (b->trait->lang == LI_ITERATOR) {
            iter = true;
        }
    }
    const Item *into = c->checked->lang.items[LI_INTO_ITERATOR];
    if (iter && into && into->value.trait && into->value.trait->generics.count == 1) {
        Bound *first = NEW(c->arena, Bound, 1);
        *first = goal_for(c->arena, into->value.trait, type);
        first->next = found;
        return first;
    }
    return found;
}

static void collect_bound(Checker *c, Parameter *p, Type type, const Node *constraint) {
    if (!constraint) {
        return;
    }
    if (constraint->kind == N_BINARY && tag_of(constraint, R_OP) == V_ADD) {
        collect_bound(c, p, type, required(constraint, R_LHS));
        collect_bound(c, p, type, required(constraint, R_RHS));
        return;
    }
    const Node *header = c->reading_header;
    c->reading_header = constraint;
    Bound b = read_bound(c, type, constraint);
    c->reading_header = header;
    if (is_effect(b.trait)) {
        check_error(c, constraint, "expected a trait");
        return;
    }
    if (b.trait) {
        append_bound(c->arena, p, b);
    } else {
        p->invalid_bound = true;
    }
}
static void inherit(Arena *arena, Parameter *p) {
    size_t count = 0;
    for (const Bound *b = p->bounds; b && count < TYPE_LIMIT; b = b->next, ++count) {
        p->invalid_bound |= b->trait->generics.params[0]->invalid_bound;
        for (const Bound *s = b->trait->supers; s; s = s->next) {
            Bound sub = *s;
            sub.inherited = true;
            sub.args = substitute_arguments(arena, b->args, s->args);
            append_bound(arena, p, sub);
        }
    }
}
void associated_bounds(Checker *c, Parameter *p, const Node *node) {
    Type self = {.kind = TYPE_PARAM, .name = p->name, .parameter = p};
    for (const Node *attr = child(node, R_ATTRIBUTES); attr; attr = attr->next) {
        if (mark_named(c->syntax, attr, "unsized")) {
            p->unsized = true;
        }
    }
    collect_bound(c, p, self, child(node, R_BOUNDS));
    inherit(c->arena, p);
}
void read_bounds(Checker *c, Generics args, size_t first) {
    Generics old = c->generics;
    c->generics = args;
    for (size_t i = first; i < args.count; ++i) {
        Parameter *p = args.params[i];
        if (p->node->kind != N_TYPE_PARAM) {
            continue;
        }
        collect_bound(c, p, args.args[i].type, child(p->node, R_BOUND));
        inherit(c->arena, p);
    }
    c->generics = old;
}
void supertraits(Checker *c, Trait *trait) {
    const Generics g = trait->generics;
    c->generics = g;
    c->exposure = tag_of(trait->item->node, R_VISIBILITY);
    collect_bound(c, g.params[0], g.args[0].type, child(trait->item->node, R_BOUNDS));
    trait->supers = g.params[0]->bounds->next;
    c->generics = (Generics){0};
    c->exposure = V_PRIVATE;
}
static Function *new_method(Checker *c, const Node *n, const char *prefix, Generics args,
                            Type owner) {
    const char *name = name_at(c, token_of(n, R_NAME));
    Function *f = NEW(c->arena, Function, 1);
    *f = (Function){.index = SIZE_MAX,
                    .name = combine(c->arena, prefix, ".", name),
                    .module = c->module,
                    .package = c->module->scope->package,
                    .node = n,
                    .owner = owner,
                    .generics = args,
                    .impl_count = args.count};
    if (!f->package->embedded) {
        enqueue(c->checked, f);
    }
    return f;
}
void nested_test(Checker *c, const Node *n) {
    diagnose(c->syntax, (Problem){.span = token_of(n, R_NAME)->span,
                                  .text = "a test stands in a module, and in no other item"});
}
static bool repeated_method(Checker *c, const Node *node, const Function *methods) {
    const Token *at = token_of(node, R_NAME);
    const Text name = spelling(c->syntax, at);
    for (const Function *f = methods; f; f = f->next_method) {
        const Token *other = token_of(f->node, R_NAME);
        const Text previous = spelling(c->syntax, other);
        if (name.length == previous.length && !memcmp(name.data, previous.data, name.length)) {
            redeclared(c->syntax, at, name_at(c, at), other);
            return true;
        }
    }
    return false;
}
void trait_items(Checker *c, Trait *trait) {
    Generics g = trait->generics;
    inherit(c->arena, g.params[0]);
    read_bounds(c, g, 1);
    const Item *item = trait->item;
    Function **tail = &trait->methods;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if (n->kind == N_TEST) {
            nested_test(c, n);
            continue;
        }
        if (is_effect(trait) && n->kind != N_FN) {
            check_error(c, n, "an effect holds functions alone");
            continue;
        }
        if (n->kind == N_ASSOC_TYPE) {
            const Token *at = token_of(n, R_NAME);
            if (child(n, R_TY)) {
                diagnose(c->syntax,
                         (Problem){.span = at->span,
                                   .text = combine(c->arena, "each impl states the type `",
                                                   name_at(c, at), "` is, and the trait none")});
            }
            for (const Node *attr = child(n, R_ATTRIBUTES); attr; attr = attr->next) {
                if (!mark_named(c->syntax, attr, "unsized")) {
                    check_error(c, attr,
                                "no such marker stands here: a program's own is of a field, a "
                                "variant, a type or a function");
                }
            }
            continue;
        }
        if (n->kind != N_FN) {
            check_error(c, n, "a trait holds functions and associated types alone");
            continue;
        }
        if (repeated_method(c, n, trait->methods)) {
            continue;
        }
        Function *f = new_method(c, n, item->name, g, g.args[0].type);
        f->trait = trait;
        *tail = f;
        tail = &f->next_method;
    }
}

Generics trait_arguments(const Bound *bound) {
    Generics args = bound->args;
    assert(args.count);
    ++args.args;
    ++args.params;
    --args.count;
    return args;
}
static Implementation *register_impl(Checker *c, const Node *n, Bound header) {
    Implementation *impl = NEW(c->arena, Implementation, 1);
    Trait *trait = header.trait;
    *impl = (Implementation){.header = header,
                             .generics = c->generics,
                             .module = c->module,
                             .node = n,
                             .next = trait->impls};
    trait->impls = impl;
    const Type type = header.args.args[0].type;
    if (trait->lang == LI_DESTROY && type.record && type.record->item) {
        type.record->item->value.record->has_destructor = true;
    }
    return impl;
}
void implement(Checker *c, const Node *block) {
    const Node *name = required(block, R_IMPLEMENTED);
    const Node *at = required(block, R_TY);
    unsafe_item(c, block, name->first);
    c->generics = parameters(c, (Generics){0}, block);
    read_bounds(c, c->generics, 0);
    c->reading_header = at;
    c->indirect = true;
    Type owner = type_expression(c, at);
    c->reading_header = name;
    Bound header = read_bound(c, owner, name);
    c->indirect = false;
    c->reading_header = NULL;
    if (owner.kind == UNKNOWN || !header.trait) {
        return;
    }
    Type bare = owner;
    while (reference(bare)) {
        assert(bare.element);
        bare = *bare.element;
    }
    if (bare.kind == TUPLE_TYPE) {
        check_error(c, at,
                    "a tuple with fields has no traits and no methods of its own: a struct does");
        return;
    }
    const char *full = bound_name(c->arena, &header);
    const char *prefix = combine(c->arena, combine(c->arena, "<", owner.name, " as "), full, ">");
    Implementation *impl = register_impl(c, block, header);
    check_default(c, impl);
    Function **tail = &impl->methods;
    Association **next_type = &impl->associated;
    for (const Node *n = child(block, R_ITEMS); n; n = n->next) {
        if (n->kind == N_TEST) {
            nested_test(c, n);
            continue;
        }
        if (n->kind == N_ASSOC_TYPE) {
            const Token *token = token_of(n, R_NAME);
            const char *id = name_at(c, token);
            if (!child(n, R_TY)) {
                diagnose(
                    c->syntax,
                    (Problem){.span = token->span,
                              .text = combine(c->arena, "`", id,
                                              "` of an impl states its type: `type Size = ...`")});
                continue;
            }
            if (child(n, R_BOUNDS) || child(n, R_ATTRIBUTES)) {
                const char *start = combine(c->arena, "`", id,
                                            "` is bounded and marked where its trait declares it, "
                                            "and an impl states its type alone: `type ");
                diagnose(c->syntax, (Problem){.span = token->span,
                                              .text = combine(c->arena, start, id, " = ...`")});
            }
            Association *binding = NEW(c->arena, Association, 1);
            *binding = (Association){.node = n, .name = id};
            *next_type = binding;
            next_type = &binding->next;
            continue;
        }
        if (n->kind != N_FN) {
            check_error(
                c, n,
                "an impl of a trait holds the functions and the associated types of the trait");
            continue;
        }
        if (repeated_method(c, n, impl->methods)) {
            continue;
        }
        Function *f = new_method(c, n, prefix, c->generics, owner);
        f->implementation = impl;
        *tail = f;
        tail = &f->next_method;
    }
}
void derive(Checker *c, const Item *item) {
    for (const Node *a = child(item->node, R_ATTRIBUTES); a; a = a->next) {
        if (!derive_marker(c->syntax, a)) {
            continue;
        }
        for (const Node *name = child(required(a, R_VALUE), R_ARGS); name; name = name->next) {
            Trait *trait = trait_at(c, name);
            if (!trait) {
                continue;
            }
            if (is_effect(trait)) {
                check_error(c, name, "expected a trait");
                continue;
            }
            if (trait->generics.count != 1) {
                wrong_generic_count(c, name, trait->item->name, trait->generics.count - 1,
                                    trait->generics.count - 1, 0);
                continue;
            }
            Generics g = parameters(c, (Generics){0}, item->node);
            read_bounds(c, g, 0);
            for (size_t i = 0; i < g.count; ++i) {
                if (g.params[i]->node->kind != N_TYPE_PARAM) {
                    continue;
                }
                Generics args = fresh_arguments(c->arena, trait->generics);
                args.args[0] = g.args[i];
                append_bound(
                    c->arena, g.params[i],
                    (Bound){.trait = trait, .args = args, .at = name, .module = c->module});
                inherit(c->arena, g.params[i]);
            }
            Generics fields = item->value.record->generics;
            fields.args = g.args;
            Type owner = record_instance(c->arena, item->value.record, fields);
            Generics args = fresh_arguments(c->arena, trait->generics);
            args.args[0].type = owner;
            c->generics = g;
            (void)register_impl(
                c, item->node,
                (Bound){.trait = trait, .args = args, .at = name, .module = c->module});
            c->generics = (Generics){0};
        }
    }
}
