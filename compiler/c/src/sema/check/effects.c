#include "effects.h"
#include "inference.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/marker_kind.h"
#include "sema/types/dynamic.h"
#include <assert.h>
#include <string.h>

bool is_effect(const Trait *trait) {
    return trait && trait->item->node->kind == N_EFFECT;
}
bool operation(const Function *f) {
    return is_effect(f->trait) || (f->implementation && is_effect(f->implementation->header.trait));
}
static const Node *default_mark(const Syntax *s, const Node *n) {
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(s, a) == MARK_DEFAULT) {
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
    if (!is_effect(trait) || owner.kind != STRUCT_TYPE || named_record(owner)->generics.count ||
        child(named_record(owner)->item->node, R_MEMBERS)) {
        check_error(c, attr,
                    "`@default` marks an impl of an effect for a struct with no fields and no "
                    "generic parameters, which a program starts with");
        return;
    }
    if (trait->initial) {
        diagnose(c->syntax, (Problem){.span = span_of(attr),
                                      .text = "the effect already has a default implementation",
                                      .note_file = &trait->initial->module->syntax->file,
                                      .note_span = span_of(trait->initial->header.at),
                                      .note = "the first is here"});
        return;
    }
    const Item *effect = trait->item, *item = named_record(owner)->item;
    const BuildCondition *known = known_at(effect->module, effect->at);
    if (!implies(known, known_at(item->module, item->at)) ||
        !implies(known, known_at(c->module, impl->header.at->first))) {
        check_error(c, attr,
                    "the default of an effect is there wherever the effect is: its type takes no "
                    "condition of its own");
    }
    trait->initial = impl;
}

static Type erased(Arena *arena, Trait *trait) {
    return object_type(arena, goal_for(arena, trait, unknown_type()));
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
    if (f->unread_signature) {
        return;
    }
    if (!has_receiver(f)) {
        why = "an operation of an effect takes `self`";
    } else if (f->params[0].type.kind != UNKNOWN && !reference(f->params[0].type)) {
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

typedef enum { OF_FUNCTION, OF_EXTERNAL, OF_FN_TYPE, OF_IMPL } UsesOf;
// Gives whether every effect of the list is one.
static bool read_uses(Checker *c, const Node *uses, UsesOf of, Effects *effects) {
    bool whole = true;
    effects->items = NEW(c->arena, UsedEffect, node_count(uses));
    for (const Node *use = uses; use; use = use->next) {
        bool dyn = tag_of(use, R_FORM) == V_DYN;
        const bool passed = of == OF_FUNCTION || of == OF_FN_TYPE;
        if (of == OF_FN_TYPE && !dyn) {
            check_error(c, use,
                        combine(c->arena, "the effect of a `fn` type is a `dyn`, `uses dyn ",
                                token_text(c->syntax, use->last),
                                "`, as its code is reached through a table"));
            dyn = true;
        }
        if (!passed && dyn) {
            check_error(c, use,
                        of == OF_IMPL
                            ? "an implementation is passed no other, and names the effect that it "
                              "asks alone, as `uses Fs`"
                            : "an external function is passed no implementation, and names its "
                              "effect alone, as `uses Out`");
        }
        Trait *trait = read_bound(c, unknown_type(), required(use, R_EFFECT), EFFECT_ONLY).trait;
        if (!trait) {
            whole = false;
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
                                         .passing = !passed ? EXTERNAL_EFFECT
                                                    : dyn   ? TABLE_EFFECT
                                                            : DIRECT_EFFECT};
        effects->count++;
        if (passed) {
            ++effects->passed;
            if (!dyn) {
                ++effects->direct;
            }
        }
    }
    return whole;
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
    const UsesOf of = n->kind == N_FN_TYPE                                  ? OF_FN_TYPE
                      : n->kind == N_FN && tag_of(n, R_LINKAGE) == V_EXTERN ? OF_EXTERNAL
                                                                            : OF_FUNCTION;
    if (!read_uses(c, uses, of, &f->effects)) {
        f->unread_signature = true;
    }
}

void no_impl_effects(Checker *c, const Node *impl) {
    const Node *uses = child(impl, R_USES);
    if (uses) {
        check_error(c, uses,
                    "an `impl` block declares no effect: each of its functions says its own");
    }
}

void read_impl_effects(Checker *c, Implementation *impl) {
    const Node *uses = child(impl->node, R_USES);
    if (!uses) {
        return;
    }
    const char *why = NULL;
    if (!is_effect(impl->header.trait)) {
        why = "the impl of a trait declares no effect: each of its functions has those that the "
              "trait gives it";
    } else if (child(impl->node, R_ATTRIBUTES)) {
        why = "a `@default` implementation uses no effect: a program starts with it, and it keeps "
              "nothing to ask";
    }
    if (why) {
        check_error(c, uses, why);
        return;
    }
    (void)read_uses(c, uses, OF_IMPL, &impl->effects);
}

bool names_effect(const Effects *effects, const Trait *effect) {
    for (size_t i = 0; i < effects->count; i++) {
        if (effects->items[i].trait == effect) {
            return true;
        }
    }
    return false;
}

static Type direct_type(Checker *c, Generics *g, const UsedEffect *use) {
    const char *name = combine(c->arena, "impl ", use->trait->item->name, "");
    Parameter *p = NEW(c->arena, Parameter, 1);
    *p = (Parameter){.name = name,
                     .node = use->at,
                     .index = g->count,
                     .unsized = true,
                     .bounds = NEW(c->arena, Bound, 1)};
    const Type type = {.kind = TYPE_PARAM, .name = name, .data.parameter = p};
    *p->bounds = goal_for(c->arena, use->trait, type);
    g->params[g->count] = p;
    g->args[g->count++] = (Argument){.type = type};
    return type;
}
static void main_effect(Checker *c, const Function *f, const UsedEffect *use) {
    const char *name = use->trait->item->name;
    const Token *at = token_of(f->node, R_NAME);
    const char *entry = f->node->kind == N_TEST ? "a test" : "`main`";
    if (!use->trait->initial && use->passing == DIRECT_EFFECT) {
        const char *start =
            combine(c->arena, combine(c->arena, entry, " uses `", name), "`, and no impl of `", "");
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(
                               c->arena, start, name,
                               "` is marked `@default`, which the program would start with")});
    }
    if (use->passing == TABLE_EFFECT) {
        const char *start =
            combine(c->arena, combine(c->arena, entry, " starts with one implementation of `", ""),
                    name, "`, and uses it as `impl ");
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
        if (!f->unread_signature &&
            (f == c->module->scope->package->entry || f->node->kind == N_TEST)) {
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
static Binding *in_force(const Checker *c, const Trait *effect) {
    for (Binding *b = c->function->constant ? NULL : c->bindings; b; b = b->outer) {
        if (b->effect == effect && reference(b->type)) {
            return b;
        }
    }
    return NULL;
}
// The `self` of the operation being checked, where its `impl` names the effect: it asks the
// implementations that it keeps, and is passed none.
static Binding *keeper(const Checker *c, const Trait *effect) {
    const Function *f = c->function;
    while (f->enclosing) {
        f = f->enclosing;
    }
    return f->implementation && names_effect(&f->implementation->effects, effect) ? &f->params[0]
                                                                                  : NULL;
}
static const char *callee_text(Checker *c, const Function *callee) {
    return callee->node->kind == N_FN_TYPE ? "this `fn`"
                                           : combine(c->arena, "`", callee->name, "`");
}
static void undeclared(Checker *c, const Node *n, const Trait *effect, const char *callee) {
    const char *prefix = combine(c->arena, "`", c->function->name, "` does not declare `");
    const char *suffix = combine(c->arena, "`, which ", callee, " uses");
    check_error(c, n, combine(c->arena, prefix, effect->item->name, suffix));
}
static Expr *implementation(Checker *c, const Node *n, const Trait *effect, const char *callee) {
    Function *caller = c->function;
    const char *name = effect->item->name;
    Binding *b = in_force(c, effect);
    if (b) {
        return binding(c, n, b);
    }
    if (caller->constant) {
        const char *prefix = combine(c->arena, callee, " uses `", "");
        check_error(c, n,
                    combine(c->arena, prefix, name,
                            "`, and what is computed as the program is compiled has no effects"));
    } else if (keeper(c, effect)) {
        const char *prefix = combine(c->arena, callee, " takes the implementation of `", name);
        check_error(c, n,
                    combine(c->arena, prefix,
                            "` that is in force, and an implementation is passed none: a `with` "
                            "puts one in force, and a call through a reference to one takes none",
                            ""));
    } else {
        undeclared(c, n, effect, callee);
    }
    return NULL;
}

static bool hold_effect(Checker *c, const Node *n, const char *callee, Trait *effect) {
    Binding *kept = in_force(c, effect) ? NULL : keeper(c, effect);
    Expr *ref = kept ? binding(c, n, kept) : implementation(c, n, effect, callee);
    Function *f = c->function;
    if (ref && f->enclosing && ref->value.binding->function != f) {
        ref->next = f->held;
        f->held = ref;
    }
    return ref != NULL;
}

bool hold_operation(Checker *c, const Node *n, const Function *f) {
    return hold_effect(c, n, callee_text(c, f), f->trait);
}

static Expr *as_table(Checker *c, const Node *n, Trait *trait, Expr *ref) {
    if (element_of(ref->type)->kind == DYN_TYPE) {
        return ref;
    }
    Type table = reference_to(c->arena, SHARED_REF, erased(c->arena, trait));
    return make_expr(c, n, ERASE, table, ref);
}
Expr *effect_value(Checker *c, const Node *at, Trait *trait) {
    if (trait->exclusive) {
        no_reference(c, at, trait);
        return make_expr(c, at, LITERAL, unknown_type(), NULL);
    }
    Expr *ref = implementation(c, at, trait, "a reference to its implementation");
    if (!ref) {
        return make_expr(c, at, LITERAL, unknown_type(), NULL);
    }
    Expr *table = as_table(c, at, trait, ref);
    return make_expr(c, at, UNMARK, table->type, table);
}

Expr *effect_receiver(Checker *c, const Node *n, Function *f) {
    signature(c->checked, f);
    // Of one with a wrong signature nothing says what a call of it uses.
    if (f->unread_signature) {
        return NULL;
    }
    if (!f->arity || f->params[0].type.kind == UNKNOWN) {
        (void)hold_operation(c, n, f);
        return NULL;
    }
    Expr *ref = implementation(c, n, f->trait, callee_text(c, f));
    if (!ref) {
        return NULL;
    }
    if (f->params[0].type.kind == MUT_REF) {
        Type type = reference_to(c->arena, MUT_REF, *element_of(ref->type));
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
        if (use->passing == EXTERNAL_EFFECT) {
            valid = hold_effect(c, n, callee_text(c, f), use->trait) && valid;
            continue;
        }
        Expr *value = implementation(c, n, use->trait, callee_text(c, f));
        if (!value) {
            valid = false;
            continue;
        }
        if (use->passing == DIRECT_EFFECT) {
            g.args[next++].type = *element_of(value->type);
        } else {
            value = as_table(c, n, use->trait, value);
        }
        *tail = value;
        tail = &value->next;
    }
    return valid;
}

// The implementation that a value given to a `with` refers to, where it is a reference to one.
static bool refers_to_one(Checker *c, Trait *effect, Type type) {
    if (type.kind != SHARED_REF) {
        return false;
    }
    const Type behind = *element_of(type);
    if (behind.kind == DYN_TYPE) {
        return object_bound(behind)->trait == effect;
    }
    const Bound goal = goal_for(c->arena, effect, behind);
    return matching_impl(c->arena, &goal).impl != NULL;
}

// Holds the code to use what the implementation at `n`, of the type `type`, asks through what it
// keeps.
static bool hold_asked(Checker *c, const Node *n, Trait *effect, Type type, Effects *asks) {
    if (type.kind == DYN_TYPE) {
        *asks = (Effects){.items = NEW(c->arena, UsedEffect, 1), .count = 1};
        *asks->items = (UsedEffect){.trait = effect, .passing = EXTERNAL_EFFECT};
        return hold_effect(c, n, "a reference to its implementation", effect);
    }
    const Bound goal = goal_for(c->arena, effect, type);
    const Implementation *impl = matching_impl(c->arena, &goal).impl;
    if (!impl) {
        return true;
    }
    *asks = impl->effects;
    const char *callee = combine(c->arena, "this implementation of `", effect->item->name, "`");
    bool held = true;
    for (size_t i = 0; i < asks->count; ++i) {
        held = hold_effect(c, n, callee, asks->items[i].trait) && held;
    }
    return held;
}

Expr *with_effect(Checker *c, const Node *n, Type want, Expect expect) {
    const Node *name = required(n, R_EFFECT);
    const Node *source = required(n, R_VALUE);
    Trait *effect = read_bound(c, unknown_type(), name, EFFECT_ONLY).trait;
    Expr *value = check_as(c, source, unknown_type(), GIVEN);
    if (!effect || value->type.kind == UNKNOWN) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    const bool referred = refers_to_one(c, effect, value->type);
    if (referred && effect->exclusive) {
        no_reference(c, source, effect);
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    const Type owner = referred ? *element_of(value->type) : value->type;
    Effects asks = {0};
    if (!hold_asked(c, source, effect, owner, &asks)) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Bound *goal = NEW(c->arena, Bound, 1);
    *goal = goal_for(c->arena, effect, owner);
    // What a later line states of its type may be what implements the effect.
    const bool open = open_argument(goal->args) != NULL;
    if (open) {
        delay_requirement(c, source, goal);
    }
    const bool given = open || check_requirement(c, source, goal);
    Binding *outer = c->bindings;
    Binding *stored = bind_name(c, name->last, value->type);
    stored->effect = effect;
    Installed *installed = NEW(c->arena, Installed, 1);
    *installed = (Installed){
        .binding = stored, .at = value->node, .asks = asks, .next = c->function->installed};
    c->function->installed = installed;
    Expr *pattern = make_expr(c, source, BOUND, value->type, NULL);
    pattern->value.binding = stored;
    Expr *ref = binding(c, source, stored);
    if (!referred) {
        ref = borrow(c, source, ref, SHARED_REF);
    } else if (owner.kind == DYN_TYPE) {
        ref = make_expr(c, source, UNMARK,
                        reference_to(c->arena, SHARED_REF, erased(c->arena, effect)), ref);
    }
    // What is no implementation is told of once: the body is checked as with one that is hidden.
    const Type in_force =
        given ? ref->type : reference_to(c->arena, SHARED_REF, erased(c->arena, effect));
    Binding *current = bind_name(c, name->last, in_force);
    current->effect = effect;
    Expr *start = make_expr(c, n, LET, unit_type(), ref);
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
