#include "effects.h"
#include "condition.h"
#include "dynamic.h"
#include "instance.h"
#include <assert.h>
#include <string.h>

static const Type unknown = {.name = "?"};
bool is_effect(const Trait *trait) {
    return trait && trait->item->node->kind == N_EFFECT;
}
bool operation(const Function *f) {
    return is_effect(f->trait) || (f->implementation && is_effect(f->implementation->header.trait));
}
static const Node *default_mark(const Syntax *s, const Node *n) {
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        const Node *value = required(a, R_VALUE);
        if (value->kind == N_NAME && equals(spelling(s, value->first), "default")) {
            return a;
        }
    }
    return NULL;
}
void check_default(Checker *c, Implementation *impl) {
    const Node *attr = default_mark(c->syntax, impl->node);
    if (!attr) {
        return;
    }
    Trait *trait = impl->header.trait;
    const Type owner = impl->header.args.args[0].type;
    if (!is_effect(trait) || owner.kind != STRUCT_TYPE || owner.record->generics.count ||
        child(owner.record->item->node, R_MEMBERS)) {
        check_error(c, attr,
                    "`@default` marks an impl of an effect for a struct with no fields and no "
                    "generic parameters, which a program starts with");
        return;
    }
    if (trait->initial) {
        diagnose(c->syntax, (Problem){.span = span_of(attr),
                                      .text = "the effect already has a default implementation",
                                      .note_file = &trait->initial->module->syntax.file,
                                      .note_span = span_of(trait->initial->header.at),
                                      .note = "the first is here"});
        return;
    }
    const Item *effect = trait->item, *item = owner.record->item;
    const BuildCondition *known = known_at(effect->module, effect->at);
    if (!implies(known, known_at(item->module, item->at)) ||
        !implies(known, known_at(c->module, impl->header.at->first))) {
        check_error(c, attr,
                    "the default of an effect is there wherever the effect is: its type takes no "
                    "condition of its own");
    }
    trait->initial = impl;
}

static Trait *effect_at(Checker *c, const Node *n) {
    const Node *base = n->kind == N_BRACKET ? required(n, R_BASE) : n;
    if (base->kind != N_NAME && base->kind != N_FIELD) {
        check_error(c, n, "expected an effect");
        return NULL;
    }
    const Item *item = lookup_item(c->module, base);
    if (!item || !item->node) {
        return NULL;
    }
    if (item->node->kind != N_EFFECT) {
        check_error(c, n, "expected an effect");
        return NULL;
    }
    if (n != base) {
        wrong_generic_count(c, n, item->name, 0, 0, node_count(child(n, R_ARGS)));
        return NULL;
    }
    check_exposure(c->module, base->last, c->exposure, item);
    return item->value.trait;
}
static Bound goal_for(Arena *arena, Trait *trait, Type owner) {
    Generics args = fresh_arguments(arena, trait->generics);
    args.args[0].type = owner;
    return (Bound){.trait = trait, .args = args};
}
static Type erased(Arena *arena, Trait *trait) {
    return object_type(arena, goal_for(arena, trait, unknown));
}
void no_reference(Checker *c, const Node *at, const Trait *trait) {
    check_error(
        c, at,
        combine(c->arena, "an operation of `", trait->item->name,
                "` changes its implementation, so nothing refers to one beside the effect"));
}
static void check_operation(Checker *c, const Function *f) {
    const Node *n = f->node;
    const Token *name = token_of(n, R_NAME);
    const char *why = NULL;
    if (!has_receiver(f)) {
        why = "an operation of an effect takes `self`";
    } else if (!reference(f->params[0].type)) {
        why = "an operation of an effect takes `self` by reference, as the implementation is there "
              "for the next one";
    } else if (child(n, R_GENERICS)) {
        why = "an operation of an effect takes no generic parameters, as a table holds one "
              "function for it";
    } else if (child(n, R_BODY)) {
        why = "an operation of an effect has no body: each implementation gives its own";
    } else {
        for (const Token *at = required(n, R_PARAMS)->last + 1; at <= n->last; at++) {
            if (at->kind == T_IDENT && equals(spelling(c->syntax, at), "Self")) {
                why = "an operation of an effect names `Self` in its `self` alone, as whoever "
                      "calls it does not know the implementation";
                break;
            }
        }
    }
    if (why) {
        diagnose(c->syntax, (Problem){.span = name->span, .text = why});
    }
}

void read_effects(Checker *c, Function *f) {
    const Node *n = f->node;
    const Node *uses = child(n, R_USES);
    if (is_effect(f->trait)) {
        check_operation(c, f);
    }
    if (!uses) {
        return;
    }
    if (operation(f)) {
        check_error(c, uses, "an operation of an effect declares no effect");
        return;
    }
    const bool external = n->kind == N_FN && tag_of(n, R_LINKAGE) == V_EXTERN;
    Effects *effects = &f->effects;
    effects->items = NEW(c->arena, UsedEffect, node_count(uses));
    for (const Node *use = uses; use; use = use->next) {
        bool dyn = tag_of(use, R_FORM) == V_DYN;
        if (n->kind == N_FN_TYPE && !dyn) {
            check_error(c, use,
                        combine(c->arena, "the effect of a `fn` type is a `dyn`, `uses dyn ",
                                copy_text(c->arena, spelling(c->syntax, use->last)),
                                "`, as its code is reached through a table"));
            dyn = true;
        }
        if (external && dyn) {
            check_error(c, use,
                        "an external function is passed no implementation, and names its effect "
                        "alone, as `uses Out`");
        }
        Trait *trait = effect_at(c, required(use, R_EFFECT));
        if (!trait) {
            continue;
        }
        size_t i = 0;
        while (i < effects->count && effects->items[i].trait->order < trait->order) {
            ++i;
        }
        if (i < effects->count && effects->items[i].trait == trait) {
            check_error(c, use, "this effect is already in the list");
            continue;
        }
        memmove(&effects->items[i + 1], &effects->items[i],
                sizeof(*effects->items) * (effects->count - i));
        effects->items[i] = (UsedEffect){.trait = trait,
                                         .at = use,
                                         .passing = external ? EXTERNAL_EFFECT
                                                    : dyn    ? TABLE_EFFECT
                                                             : DIRECT_EFFECT};
        effects->count++;
        if (!external) {
            ++effects->passed;
            if (!dyn) {
                ++effects->direct;
            }
        }
    }
}

static Type direct_type(Checker *c, Generics *g, const UsedEffect *use) {
    const char *name = combine(c->arena, "impl ", use->trait->item->name, "");
    Parameter *p = NEW(c->arena, Parameter, 1);
    *p = (Parameter){.name = name,
                     .node = use->at,
                     .index = g->count,
                     .unsized = true,
                     .bounds = NEW(c->arena, Bound, 1)};
    const Type type = {.kind = TYPE_PARAM, .name = name, .parameter = p};
    *p->bounds = goal_for(c->arena, use->trait, type);
    g->params[g->count] = p;
    g->args[g->count++] = (Argument){.type = type};
    return type;
}
static void main_effect(Checker *c, const Function *f, const UsedEffect *use) {
    const char *name = use->trait->item->name;
    const Token *at = token_of(f->node, R_NAME);
    if (!use->trait->initial) {
        const char *start = combine(c->arena, "`main` uses `", name, "`, and no impl of `");
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(
                               c->arena, start, name,
                               "` is marked `@default`, which the program would start with")});
    }
    if (use->passing == TABLE_EFFECT) {
        const char *start = combine(c->arena, "`main` starts with one implementation of `", name,
                                    "`, and uses it as `impl ");
        diagnose(c->syntax,
                 (Problem){.span = at->span, .text = combine(c->arena, start, name, "`")});
    }
}
void effect_parameters(Checker *c, Function *f) {
    Effects effects = f->effects;
    if (!effects.passed) {
        return;
    }
    Generics *g = &f->generics;
    if (effects.direct) {
        size_t count = g->count + effects.direct;
        Generics all = {.params = (Parameter **)NEW(c->arena, Parameter *, count),
                        .args = NEW(c->arena, Argument, count),
                        .count = g->count};
        for (size_t i = 0; i < g->count; i++) {
            all.params[i] = g->params[i];
            all.args[i] = g->args[i];
        }
        *g = all;
    }
    for (size_t i = 0; i < effects.count; i++) {
        const UsedEffect *use = &effects.items[i];
        if (f == c->checked->entry) {
            main_effect(c, f, use);
        }
        const Type owner =
            use->passing == DIRECT_EFFECT ? direct_type(c, g, use) : erased(c->arena, use->trait);
        Binding *b = &f->params[f->arity];
        *b = (Binding){.at = use->at->last,
                       .name = use->trait->item->name,
                       .effect = use->trait,
                       .function = f,
                       .type = reference_to(c->arena, SHARED_REF, owner),
                       .slot = f->arity + 1,
                       .outer = f->arity ? b - 1 : NULL,
                       .previous = f->arity ? b - 1 : NULL};
        ++f->arity;
    }
}
static Expr *binding(Checker *c, const Node *n, Binding *b) {
    Expr *ref = make_expr(c, n, BINDING, b->type, NULL);
    ref->value.binding = b;
    return ref;
}
static Expr *implementation(Checker *c, const Node *n, Trait *effect, const Function *callee) {
    Function *caller = c->function;
    const char *name = effect->item->name;
    if (!caller->constant) {
        for (Binding *b = c->bindings; b; b = b->outer) {
            if (b->effect == effect && reference(b->type)) {
                return binding(c, n, b);
            }
        }
    }
    const char *prefix = NULL, *text = NULL;
    if (caller->constant) {
        prefix = combine(c->arena, "`", callee ? callee->name : name, "` uses `");
        text = combine(c->arena, prefix, name,
                       "`, and what is computed as the program is compiled has no effects");
    } else {
        prefix = combine(c->arena, "`", caller->name, "` does not declare `");
        const char *suffix = callee && callee->node->kind == N_FN_TYPE ? "`, which this `fn` uses"
                             : callee ? combine(c->arena, "`, which `", callee->name, "` uses")
                                      : "`, which a reference to its implementation uses";
        text = combine(c->arena, prefix, name, suffix);
    }
    check_error(c, n, text);
    return NULL;
}

static Expr *as_table(Checker *c, const Node *n, Trait *trait, Expr *ref) {
    if (ref->type.element->kind == DYN_TYPE) {
        return ref;
    }
    Type table = reference_to(c->arena, SHARED_REF, erased(c->arena, trait));
    return make_expr(c, n, ERASE, table, ref);
}
Expr *effect_value(Checker *c, const Node *at, Trait *trait) {
    if (trait->exclusive) {
        no_reference(c, at, trait);
        return make_expr(c, at, LITERAL, unknown, NULL);
    }
    Expr *ref = implementation(c, at, trait, NULL);
    if (!ref) {
        return make_expr(c, at, LITERAL, unknown, NULL);
    }
    Expr *table = as_table(c, at, trait, ref);
    return make_expr(c, at, UNMARK, table->type, table);
}

Expr *effect_receiver(Checker *c, const Node *n, Function *f) {
    Expr *ref = implementation(c, n, f->trait, f);
    if (!ref || !f->arity) {
        return NULL;
    }
    if (f->params[0].type.kind == MUT_REF) {
        Type type = reference_to(c->arena, MUT_REF, *ref->type.element);
        return make_expr(c, n, IMPLEMENTATION, type, ref);
    }
    return ref;
}
bool pass_effects(Checker *c, const Node *n, const Function *f, Generics g, Expr **tail) {
    const Effects effects = f->effects;
    size_t next = g.count - effects.direct;
    bool valid = true;
    for (size_t i = 0; i < effects.count; i++) {
        const UsedEffect *use = &effects.items[i];
        Expr *value = implementation(c, n, use->trait, f);
        if (!value) {
            valid = false;
            continue;
        }
        switch (use->passing) {
        case EXTERNAL_EFFECT:
            continue;
        case DIRECT_EFFECT:
            g.args[next++].type = *value->type.element;
            break;
        case TABLE_EFFECT:
            value = as_table(c, n, use->trait, value);
            break;
        }
        *tail = value;
        tail = &value->next;
    }
    return valid;
}

Expr *with_effect(Checker *c, const Node *n, Type want, Expect expect) {
    const Node *name = required(n, R_EFFECT);
    const Node *source = required(n, R_VALUE);
    Trait *effect = effect_at(c, name);
    Expr *value = check_as(c, source, unknown, GIVEN);
    if (!effect || value->type.kind == UNKNOWN) {
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    const Bound goal = goal_for(c->arena, effect, value->type);
    if (!check_requirement(c, source, &goal)) {
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    Binding *outer = c->bindings;
    Binding *stored = bind_name(c, name->last, value->type);
    stored->effect = effect;
    Expr *pattern = make_expr(c, source, BOUND, value->type, NULL);
    pattern->value.binding = stored;
    Expr *ref = borrow(c, source, binding(c, source, stored), SHARED_REF);
    Binding *current = bind_name(c, name->last, ref->type);
    current->effect = effect;
    Expr *start = make_expr(c, n, LET, (Type){.name = "()", .kind = UNIT}, ref);
    start->value.binding = current;
    const Node *body = required(n, R_BODY);
    start->next = check_as(c, body, want, expect);
    c->bindings = outer;
    Expr *block = make_expr(c, n, BLOCK, start->next->type, start);
    Expr *arm = match_arm(c, n, pattern, block);
    arm->next = value;
    Expr *e = make_expr(c, n, MATCH, block->type, arm);
    e->value.arity = 1;
    return e;
}

void start_effects(Checked *checked) {
    Function *main_fn = checked->entry;
    if (!main_fn || !main_fn->effects.passed || main_fn->invalid ||
        main_fn->arity != main_fn->effects.passed) {
        return;
    }
    Arena *arena = checked->program->arena;
    Function *start = NEW(arena, Function, 1);
    *start = (Function){.module = main_fn->module,
                        .package = main_fn->package,
                        .node = main_fn->node,
                        .name = "start",
                        .qualified = "start",
                        .result = main_fn->result};
    Checker c = {.arena = arena,
                 .checked = checked,
                 .module = start->module,
                 .syntax = &start->module->syntax,
                 .function = start};
    const Node *n = main_fn->node;
    Expr *call = make_expr(&c, n, CALL, main_fn->result, NULL);
    Expr **tail = &call->first;
    Generics g = fresh_arguments(arena, main_fn->generics);
    for (size_t i = 0; i < main_fn->effects.count; i++) {
        const UsedEffect *use = &main_fn->effects.items[i];
        if (!use->trait->initial || use->passing != DIRECT_EFFECT) {
            return;
        }
        const Type type = use->trait->initial->header.args.args[0].type;
        g.args[i].type = type;
        Expr *value = make_expr(&c, use->at, STRUCT, type, NULL);
        *tail = borrow(&c, use->at, value, SHARED_REF);
        tail = &(*tail)->next;
    }
    call->value.callee = function_instance(arena, main_fn, g);
    start->body = call;
    checked->entry = start;
    enqueue(checked, start);
}
