#include "effects.h"
#include "base/arena.h"
#include "dispatch.h"
#include "expect.h"
#include "expr.h"
#include "fallible.h"
#include "inference.h"
#include "methods.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/context.h"
#include "sema/resolve/declare.h"
#include "sema/resolve/marker_kind.h"
#include "sema/resolve/packages.h"
#include "sema/resolve/path.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/traits.h"
#include "sema/resolve/warnings.h"
#include "sema/resolve/when.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include "syntax/token.h"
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
static void check_operation(Checker *c, const Function *f) {
    const Node *n = f->node;
    const Token *name = token_of(n, R_NAME);
    const char *why = NULL;
    if (f->unread_signature) {
        return;
    }
    if (!has_receiver(f)) {
        why = "an operation of an effect takes `self`";
    } else if (f->params[0].type.kind != UNKNOWN && f->params[0].type.kind != SHARED_REF) {
        why = "an operation of an effect takes `self: &Self`, as several threads may call one "
              "implementation at once";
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

typedef enum { OF_FUNCTION, OF_EXTERNAL, OF_FN_TYPE, OF_IMPL, OF_CALL, OF_SET } UsesOf;
static const char *const dyn_refused[] = {
    [OF_EXTERNAL] = "an external function is passed no implementation, and names its effect alone, "
                    "as `{Out}`",
    [OF_IMPL] = "an implementation is passed no other, and names the effect that it asks alone, as "
                "`{Fs}`",
    [OF_CALL] = "a call names the effect that it uses alone, as `{Fs}`",
    [OF_SET] = "a set names its effects alone, as `{Clock, Net}`, and stands after `dyn` where it "
               "is used",
};
const Item *set_named(const Module *module, const Node *use) {
    const Item *item = read_module_path(module, required(use, R_EFFECT)).item;
    return item && item->node->kind == N_EFFECT_SET ? item : NULL;
}
size_t effects_named(const Module *module, const Node *uses) {
    size_t count = 0;
    for (const Node *use = uses; use; use = use->next) {
        const Item *set = set_named(module, use);
        count += set ? node_count(child(set->node, R_EFFECTS)) : 1;
    }
    return count;
}
// Puts `use` in the one order that every list of effects has.
static void add_use(Checker *c, Effects *effects, UsedEffect use) {
    const Trait *trait = use.trait;
    size_t i = 0;
    while (i < effects->count && effects->items[i].trait->order < trait->order) {
        ++i;
    }
    if (i < effects->count && effects->items[i].trait == trait) {
        check_error(c, use.at,
                    combine(c->arena, "`", trait->item->name, "` is already in the list"));
        return;
    }
    memmove(&effects->items[i + 1], &effects->items[i],
            sizeof(*effects->items) * (effects->count - i));
    effects->items[i] = use;
    effects->count++;
    if (use.passing != EXTERNAL_EFFECT) {
        ++effects->passed;
    }
    if (use.passing == DIRECT_EFFECT) {
        ++effects->direct;
    }
}
// Gives whether every effect of the list is one.
static bool read_uses(Checker *c, const Node *uses, UsesOf of, Effects *effects) {
    bool whole = true;
    effects->items = NEW(c->arena, UsedEffect, effects_named(c->module, uses));
    for (const Node *use = uses; use; use = use->next) {
        const Node *name = required(use, R_EFFECT);
        bool dyn = tag_of(use, R_FORM) == V_DYN;
        const bool passed = of == OF_FUNCTION || of == OF_FN_TYPE;
        if (of == OF_FN_TYPE && !dyn) {
            check_error(c, use,
                        combine(c->arena, "the effect of a `fn` type is a `dyn`, `fn{dyn ",
                                token_text(c->syntax, use->last),
                                "}()`, as its code is reached through a table"));
            dyn = true;
        }
        if (!passed && dyn) {
            check_error(c, use, dyn_refused[of]);
        }
        UsedEffect one = {.at = use,
                          .passing = !passed ? EXTERNAL_EFFECT
                                     : dyn   ? TABLE_EFFECT
                                             : DIRECT_EFFECT};
        const Item *set = set_named(c->module, use);
        if (set && of == OF_SET) {
            check_error(c, use, "a set holds effects and no other set");
            whole = false;
        } else if (set) {
            // Names it, for what brought the name to be read.
            (void)item_at_path(c->module, name, read_module_path(c->module, name));
            read_effect_set(c, set);
            if (set->value.set->state == SET_WRONG) {
                whole = false;
                continue;
            }
            const Effects *held = &set->value.set->effects;
            for (size_t i = 0; i < held->count; ++i) {
                one.trait = held->items[i].trait;
                check_exposure(c->module, name->last, c->exposure, one.trait->item);
                add_use(c, effects, one);
            }
        } else {
            one.trait = read_bound(c, unknown_type(), name, EFFECT_ONLY).trait;
            if (one.trait) {
                add_use(c, effects, one);
            } else {
                whole = false;
            }
        }
    }
    return whole;
}
void read_effect_set(Checker *c, const Item *item) {
    EffectSet *set = item->value.set;
    if (set->state != SET_UNREAD) {
        return;
    }
    const Tag exposure = exposed_by(item->module, item->node, V_EXPORTED);
    Checker own =
        item_context(c->checked, item->module, (Generics){0}, (Reading){.exposure = exposure});
    const Node *uses = child(item->node, R_EFFECTS);
    const char *why = exposure == V_EXPORTED
                          ? "a set of effects is `local` or `pub`, as another package is told each "
                            "effect itself"
                      : uses && !uses->next
                          ? "a set names two effects or more, as one has a name already"
                          : NULL;
    if (why) {
        diagnose(own.syntax, (Problem){.span = item->at->span, .text = why});
    }
    set->state = read_uses(&own, uses, OF_SET, &set->effects) ? SET_READ : SET_WRONG;
}

void read_effects(Checker *c, Function *f) {
    const Node *n = f->node;
    const Node *uses = child(n, R_EFFECTS);
    if (operation(f)) {
        if (uses) {
            check_error(c, uses, "an operation of an effect declares no effect");
            Effects unused = {0};
            if (!read_uses(c, uses, OF_FUNCTION, &unused)) {
                f->unread_signature = true;
            }
        }
        if (f->trait) {
            check_operation(c, f);
        }
        return;
    }
    if (!uses) {
        return;
    }
    const UsesOf of = n->kind == N_FN_TYPE ? OF_FN_TYPE : c_function(f) ? OF_EXTERNAL : OF_FUNCTION;
    if (!read_uses(c, uses, of, &f->effects)) {
        f->unread_signature = true;
    }
}

void no_impl_effects(Checker *c, const Node *impl) {
    const Node *uses = child(impl, R_EFFECTS);
    if (uses) {
        check_error(c, uses,
                    "an `impl` block declares no effect: each of its functions says its own");
    }
}

void read_impl_effects(Checker *c, Implementation *impl) {
    const Node *uses = child(impl->node, R_EFFECTS);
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
