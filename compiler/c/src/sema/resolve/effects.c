#include "effects.h"
#include "base/arena.h"
#include "checker.h"
#include "condition.h"
#include "context.h"
#include "marker_kind.h"
#include "path.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/dynamic.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include "when.h"
#include <string.h>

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

Type erased(Arena *arena, Trait *trait) {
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
bool read_uses(Checker *c, const Node *uses, UsesOf of, Effects *effects) {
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
