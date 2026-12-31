#include "effects.h"
#include "base/arena.h"
#include "expect.h"
#include "expr.h"
#include "fallible.h"
#include "inference.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/effects.h"
#include "sema/resolve/on_demand.h"
#include "sema/resolve/packages.h"
#include "sema/resolve/requirements.h"
#include "sema/resolve/traits.h"
#include "sema/resolve/warnings.h"
#include "sema/types/effect_holds.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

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
static bool declared_to_c(const Checker *c, const Trait *effect) {
    const Function *f = c->function->enclosing ? c->function->enclosing : c->function;
    return c_function(f) && names_effect(&f->effects, effect);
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
static bool same_package(const Checker *c, const Function *callee) {
    return callee->package == c->module->scope->package;
}
// Keeps that the code at `n` uses `effect`, as `callee` does, for the call there to be held to. A
// function that is no call's hides what it uses, and is one of the same package.
static void ask(Checker *c, const Node *n, const Trait *effect, const Function *callee,
                const Function *runs, bool said) {
    const bool allowed = !c->function->constant &&
                         (in_force(c, effect) || keeper(c, effect) || declared_to_c(c, effect));
    if (n->kind == N_CALL) {
        Asked *asked = NEW(c->arena, Asked, 1);
        *asked = (Asked){.effect = effect,
                         .callee = callee,
                         .runs = runs,
                         .said = said || callee->effect_owner == effect,
                         .allowed = allowed,
                         .before = c->asked};
        c->asked = asked;
    } else if (allowed && callee->node->kind != N_FN_TYPE && !same_package(c, runs)) {
        const char *start =
            combine(c->arena, callee_text(c, callee), " uses `", effect->item->name);
        check_error(c, n,
                    combine(c->arena, start,
                            "`, which its name alone does not say: a closure that calls it does",
                            ""));
    }
}
// What a call of `f` with the arguments `g` runs: for a trait's function of a type that is known,
// what the impl gives.
static const Function *function_run(Checker *c, const Function *f, Generics g) {
    if (!f->trait || f->implementation) {
        return f;
    }
    Bound goal = {.trait = f->trait, .args = fresh_arguments(c->arena, g)};
    goal.args.count = f->impl_count;
    for (size_t i = 0; i < goal.args.count; i++) {
        goal.args.args[i] = g.args[i];
        goal.args.args[i].type = resolve_type(c->arena, g.args[i].type);
    }
    const uint8_t kind = goal.args.args[0].type.kind;
    if (kind == TYPE_PARAM || kind == DYN_TYPE || open_arguments(goal.args) ||
        wrong_argument(goal.args)) {
        return f;
    }
    const Implementation *impl = matching_impl(c->arena, &goal).impl;
    const char *name = token_text(f->module->syntax, token_of(f->node, R_NAME));
    const Function *given = impl ? named_method(impl->methods, name) : NULL;
    return given ? given : f;
}
static const Asked *asked_of(const Asked *last, const Asked *around, const Trait *effect) {
    while (last != around && last->effect != effect) {
        last = last->before;
    }
    return last != around ? last : NULL;
}
// Whether the call itself says that it uses the effect. A value does not tell whose its type is.
static bool by_call(const Checker *c, const Asked *asked) {
    return asked->callee->node->kind == N_FN_TYPE ||
           (!asked->said && !same_package(c, asked->runs));
}
// Writes those that are not named, the first asked first.
static void write_unnamed(const Checker *c, Buffer *out, const Asked *last, const Asked *around,
                          const Effects *named) {
    if (last == around) {
        return;
    }
    write_unnamed(c, out, last->before, around, named);
    if (last->allowed && by_call(c, last) && !names_effect(named, last->effect)) {
        write_string(out, out->length ? ", " : "");
        write_string(out, last->effect->item->name);
    }
}
// Holds the call to name each effect it uses. A name that says nothing is a warning, so that a
// function that uses less breaks no build.
void hold_to_named(Checker *c, const Node *call, const Asked *around, const Expr *value) {
    const Asked *last = c->asked;
    const Node *written = child(call, R_EFFECTS);
    c->asked = around;
    if (last == around && !written) {
        return;
    }
    Effects named = {0};
    if (!read_uses(c, written, OF_CALL, &named)) {
        return;
    }
    Buffer unnamed = {.arena = c->arena};
    write_unnamed(c, &unnamed, last, around, &named);
    if (unnamed.length) {
        repeat(&unnamed, 0, 1);
        const Function *callee = last->callee;
        const char *start = combine(c->arena, callee_text(c, callee), " uses `{", unnamed.data);
        const char *of =
            callee->node->kind == N_FN_TYPE
                ? "}`, and a call of a value says so before its `(`"
                : "}`, and a call of another package's function says so before its `(`";
        check_error(c, call, combine(c->arena, start, of, ""));
    }
    for (size_t i = 0; i < named.count; i++) {
        const UsedEffect *use = &named.items[i];
        const Asked *asked = asked_of(last, around, use->trait);
        const char *name = use->trait->item->name;
        if (!asked && value->type.kind == UNKNOWN) {
            // What is wrong with the call may be why it uses nothing.
            continue;
        }
        if (!asked) {
            warn_at(c->module, use->at, combine(c->arena, "this call does not use `", name, "`"));
        } else if (asked->said) {
            warn_at(c->module, use->at,
                    combine(c->arena, "what is called says `", name, "` already"));
        } else if (!by_call(c, asked)) {
            warn_at(c->module, use->at,
                    combine(c->arena, "a call within a package does not name what it uses: `", name,
                            "` is left out"));
        }
    }
}
static Expr *implementation(Checker *c, const Node *n, const Trait *effect, const char *callee) {
    Function *caller = c->function;
    const char *name = effect->item->name;
    Binding *b = in_force(c, effect);
    if (b) {
        note_effect_use(caller, effect->item, span_of(n));
        return binding(c, n, b);
    }
    const Function *body = caller;
    while (body->enclosing) {
        body = body->enclosing;
    }
    if (body->constant) {
        const char *prefix = combine(c->arena, callee, " uses `", "");
        check_error(c, n,
                    combine(c->arena, prefix, name,
                            "`, and what is computed as the program is compiled has no effects"));
    } else if (keeper(c, effect) || declared_to_c(c, effect)) {
        note_effect_use(caller, effect->item, span_of(n));
        const char *prefix = combine(c->arena, callee, " takes the implementation of `", name);
        const char *who = declared_to_c(c, effect)
                              ? "` that is in force, and C hands this function none: "
                              : "` that is in force, and an implementation is passed none: ";
        check_error(
            c, n,
            combine(
                c->arena, prefix, who,
                "a `with` puts one in force, and a call through a reference to one takes none"));
    } else {
        undeclared(c, n, effect, callee);
    }
    return NULL;
}

static bool hold_effect(Checker *c, const Node *n, const char *callee, Trait *effect) {
    const bool installed = in_force(c, effect) != NULL;
    if (!installed && declared_to_c(c, effect)) {
        note_effect_use(c->function, effect->item, span_of(n));
        if (c->function->enclosing) {
            check_error(
                c, n,
                combine(c->arena, "no `", effect->item->name,
                        "` is in force in a function that C calls, for this closure to hold"));
            return false;
        }
        return true;
    }
    Binding *kept = installed ? NULL : keeper(c, effect);
    if (kept) {
        note_effect_use(c->function, effect->item, span_of(n));
    }
    Expr *ref = kept ? binding(c, n, kept) : implementation(c, n, effect, callee);
    Function *f = c->function;
    if (ref && f->enclosing && ref->value.binding->function != f) {
        ref->next = f->held;
        f->held = ref;
    }
    return ref != NULL;
}

bool hold_operation(Checker *c, const Node *n, const Function *f, bool said) {
    ask(c, n, f->trait, f, f, said);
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
    if (f->unread_signature || !has_receiver(f)) {
        return NULL;
    }
    if (f->params[0].type.kind == UNKNOWN) {
        (void)hold_operation(c, n, f, true);
        return NULL;
    }
    ask(c, n, f->trait, f, f, true);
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
    const Function *runs = effects.count ? function_run(c, f, g) : f;
    size_t next = g.count - effects.direct;
    bool valid = true;
    for (size_t i = 0; i < effects.count; i++) {
        const UsedEffect *use = &effects.items[i];
        ask(c, n, use->trait, f, runs, false);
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
    const Type owner = referred ? *element_of(value->type) : value->type;
    Effects asks = {0};
    if (!hold_asked(c, source, effect, owner, &asks)) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Bound *goal = NEW(c->arena, Bound, 1);
    *goal = goal_for(c->arena, effect, owner);
    // What a later line states of its type may be what implements the effect.
    const bool open = open_arguments(goal->args);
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
