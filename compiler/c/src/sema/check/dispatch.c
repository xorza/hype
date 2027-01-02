#include "dispatch.h"
#include "call.h"
#include "inference.h"
#include "methods.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/brought.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/member_constant.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/traits.h"
#include "sema/resolve/variables.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

// Whether an impl, or the language, is of `trait` for `owner`, whatever its bounds ask.
static bool candidate(Checker *c, Trait *trait, Type owner) {
    Generics args = fresh_arguments(c->arena, trait->generics);
    for (size_t i = 0; i < args.count; ++i) {
        args.args[i].type = owner;
    }
    const Bound goal = {.trait = trait, .args = args};
    if (builtin_trait(&goal)) {
        return true;
    }
    // Method lookup matches only the receiver. The call reports the bounds
    // of the chosen impl once its arguments are known.
    for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
        const Type pattern = impl->header.args.args[0].type;
        if (pattern.kind == TYPE_PARAM || pattern.kind == owner.kind) {
            Generics given = fresh_arguments(c->arena, impl->generics);
            infer(given, pattern, owner);
            if (same_type(substitute(c->arena, given, pattern), owner) &&
                !shut_out(c->arena, impl, 0, owner)) {
                return true;
            }
        }
    }
    return false;
}
// Whether `trait` holds of `owner`, as far as that tells of its arguments.
static bool held(Checker *c, Trait *trait, Type owner) {
    if (owner.open || trait->generics.count > 1) {
        return true;
    }
    const Bound goal = goal_for(c->arena, trait, owner);
    return select_impl(c->arena, &goal).kind != MISSING;
}
Brought traits_brought(Checker *c, Type owner, const Token *at) {
    Brought found = {0};
    if (owner.kind == DYN_TYPE) {
        // It has the functions of its trait, whatever the file names.
        return found;
    }
    const char *name = token_text(c->syntax, at);
    const NamedPackages packages = packages_named(c->module);
    for (size_t i = 0; i < packages.count; ++i) {
        const NamedPackage of = packages.all[i];
        for (const Module *m = of.package->modules; m; m = m->next) {
            for (const Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind != N_TRAIT || !method_of(item->value.trait, name) ||
                    !visible_from(c->module, m, item->node)) {
                    continue;
                }
                // What the file declares by its name stands in the way of a `use`.
                if (!file_declares(c->module, item->name) &&
                    item_named(c->module, item->name) != item &&
                    candidate(c, item->value.trait, owner) && held(c, item->value.trait, owner)) {
                    add_brought(c->arena, &found, of, m, item->name);
                }
            }
        }
    }
    return found;
}
static void refuse_either(Checker *c, const Token *at, const Trait *first, const Trait *second) {
    const char *name = token_text(c->syntax, at);
    const Item *one = first->item, *other = second->item;
    const Note notes[2] = {note_at(one->module->syntax, one->at->span, "one trait that gives it"),
                           note_at(other->module->syntax, other->at->span, "another")};
    diagnose(c->syntax, with_notes(c->arena,
                                   (Problem){.span = at->span,
                                             .text = COMBINE(c->arena, "two traits give `", name,
                                                             "`: name the one called, `Trait.",
                                                             name, "(value)`")},
                                   notes, 2));
}
static bool has_methods(Type owner) {
    return owner.kind != UNKNOWN && owner.kind != NEVER &&
           (owner.kind != ARRAY_TYPE || element_if_any(owner));
}

// The function that one of `bounds`, those of `owner`, gives by the name at `at`.
static Function *given_by_bound(Checker *c, Type owner, const Token *at, const Bound *bounds) {
    if (!has_methods(owner)) {
        return NULL;
    }
    const char *name = token_text(c->syntax, at);
    Function *found = NULL;
    const Bound *giving = NULL;
    for (const Bound *b = bounds; b; b = b->next) {
        Function *f = method_of(b->trait, name);
        // One that states other types beside is no other bound.
        if (!f || (found && giving->trait == b->trait && same_arguments(giving->args, b->args))) {
            continue;
        }
        if (found) {
            // Two bounds by one trait differ in their arguments, and which is meant is not known.
            refuse_either(c, at, found->trait, b->trait);
            break;
        }
        found = f;
        giving = b;
    }
    return found;
}

static void note_giver(Function *two[2], Function *f) {
    if (!two[0]) {
        two[0] = f;
    } else if (!two[1] && f != two[0]) {
        two[1] = f;
    }
}

// The function that a trait the file names gives `owner` by the name at `at`. An impl for every
// type gives one to a type that lacks its bound too, which is told of the bound, where no other
// trait gives one.
static Function *given_by_impl(Checker *c, Type owner, const Token *at) {
    if (!has_methods(owner)) {
        return NULL;
    }
    const char *name = token_text(c->syntax, at);
    const Scope *scope = c->module->scope;
    // The first two of all that give one, and of those that hold of the type. One that runs
    // elsewhere than the body counts where no other is.
    Function *all[2] = {NULL, NULL}, *kept[2] = {NULL, NULL};
    bool suited = false;
    for (size_t i = 0; i < scope->trait_count; ++i) {
        Trait *trait = scope->traits[i];
        Function *f = method_of(trait, name);
        if (!f || (suited && !suits(c, f)) || !candidate(c, trait, owner)) {
            continue;
        }
        if (!suited && suits(c, f)) {
            suited = true;
            all[0] = all[1] = kept[0] = kept[1] = NULL;
        }
        note_giver(all, f);
        if (held(c, trait, owner)) {
            note_giver(kept, f);
        }
    }
    Function **given = kept[0] ? kept : all;
    if (given[1]) {
        refuse_either(c, at, given[0]->trait, given[1]->trait);
    }
    return given[0];
}

typedef struct {
    Type first;
    size_t differing;
} Fits;

static bool states_same(Type one, Type other, size_t index) {
    if (!record_if_any(one) || !record_if_any(other)) {
        return false;
    }
    const Generics a = named_record(one)->generics, b = named_record(other)->generics;
    return index < a.count && index < b.count && !open_argument(a.args[index]) &&
           same_argument(a.args[index], b.args[index]);
}

static Fits fitting_impls(Checker *c, Type owner, const Token *at) {
    Fits fits = {.differing = SIZE_MAX};
    const Scope *scope = c->module->scope;
    const char *name = token_text(c->syntax, at);
    for (size_t i = 0; i < scope->trait_count; ++i) {
        const Trait *trait = scope->traits[i];
        if (!method_of(trait, name)) {
            continue;
        }
        for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
            Type pattern = impl->header.args.args[0].type;
            if (record_if_any(owner) && record_if_any(pattern) &&
                named_record(pattern)->item != named_record(owner)->item) {
                continue;
            }
            const Type own = open_impl_owner(c->arena, impl);
            if (own.kind == UNKNOWN || !could_be(owner, own) ||
                shut_out(c->arena, impl, 0, owner)) {
                continue;
            }
            if (fits.first.kind == UNKNOWN) {
                fits.first = own;
                if (!record_if_any(owner)) {
                    return fits;
                }
                continue;
            }
            // Report the first argument in declaration order that the impls do not all state alike.
            const Generics g = named_record(owner)->generics;
            for (size_t j = 0; j < g.count && j < fits.differing; ++j) {
                if (open_argument(g.args[j]) && !states_same(fits.first, own, j)) {
                    fits.differing = j;
                    break;
                }
            }
        }
    }
    return fits;
}
// Whether `type` is that of a number literal, and the numbers of its kind have a method `name` of
// their own.
static bool some_number_has(const Checker *c, Type type, const char *name) {
    return (type.kind == UNBOUND_INT && method_named(c->checked, primitive("i32"), name)) ||
           (type.kind == UNBOUND_FLOAT && method_named(c->checked, primitive("f32"), name));
}
bool possible_method(Checker *c, Type owner, const Token *at) {
    return some_number_has(c, owner, token_text(c->syntax, at)) ||
           (owner.open &&
            (owner.kind == TYPE_PARAM || fitting_impls(c, owner, at).first.kind != UNKNOWN));
}
Function *bound_method(Checker *c, Type owner, const Token *at) {
    const Bound *bounds = bounds_of(c, owner);
    return given_by_bound(c, owner, at, bounds);
}

// A parameter has the functions of its bounds, and where these have none by the name, those that an
// impl for every type gives.
static Function *trait_method(Checker *c, Type owner, const Token *at) {
    Function *bound = owner.kind == TYPE_PARAM ? bound_method(c, owner, at) : NULL;
    return bound ? bound : given_by_impl(c, owner, at);
}

Function *trait_method_of_type(Checker *c, Type *owner, const Node *base, const Token *at) {
    Function *method = trait_method(c, *owner, at);
    if (method || !owner->open || !record_if_any(*owner)) {
        return method;
    }
    const Fits fits = fitting_impls(c, *owner, at);
    if (fits.differing != SIZE_MAX) {
        cannot_infer(c, base, named_record(*owner)->generics.params[fits.differing]->name);
        return NULL;
    }
    if (fits.first.kind == UNKNOWN || !equate(c->arena, fits.first, *owner)) {
        return NULL;
    }
    *owner = resolve_type(c->arena, *owner);
    return trait_method(c, *owner, at);
}
Lang numbers_bounding(Checker *c, Type type) {
    Lang least = LI_NONE;
    if (type.kind != TYPE_PARAM) {
        return least;
    }
    for (const Bound *b = bounds_of(c, type); b; b = b->next) {
        const Lang lang = b->trait->lang;
        const bool numbers = lang == LI_NUMBER || lang == LI_INTEGER || lang == LI_FLOAT;
        if (numbers && (least == LI_NONE || least == LI_NUMBER)) {
            least = lang;
        }
    }
    return least;
}
Function *number_method(Checker *c, Type owner, const Token *at) {
    const Lang numbers = numbers_bounding(c, owner);
    if (numbers == LI_NONE) {
        return NULL;
    }
    Function *f = number_item(c->checked, numbers, token_text(c->syntax, at));
    return f && !f->constant && (f->numbers == numbers || f->numbers == LI_NUMBER) ? f : NULL;
}
bool trait_suits_better(Checker *c, Type owner, const Token *at, const Function *own) {
    if (suits(c, own)) {
        return false;
    }
    const Function *given = given_by_impl(c, owner, at);
    return given && suits(c, given) && held(c, given->trait, owner);
}
Function *receiver_method(Checker *c, Type owner, const Token *at) {
    const char *name = token_text(c->syntax, at);
    if (owner.kind == DYN_TYPE) {
        return given_by_bound(c, owner, at, object_bound(owner));
    }
    Function *method = bound_method(c, owner, at);
    if (method) {
        return method;
    }
    method = given_by_impl(c, owner, at);
    if (owner.kind == TYPE_PARAM) {
        Function *of_number = number_method(c, owner, at);
        return !method || (of_number && !suits(c, method) && suits(c, of_number)) ? of_number
                                                                                  : method;
    }
    Function *own = method_named(c->checked, owner, name);
    if (!method || (own && !held(c, method->trait, owner))) {
        return own;
    }
    if (!own || !visible_from(c->module, own->module, own->node)) {
        return method;
    }
    if (suits(c, own) != suits(c, method)) {
        return suits(c, own) ? own : method;
    }
    const Item *trait = method->trait->item;
    const char *id = record_if_any(owner) ? named_record(owner)->item->name : owner.name;
    const char *text = COMBINE(c->arena, "`", id, "` has its own `", name, "`, and `", trait->name,
                               "` gives it one: name the one called, `", id, ".", name,
                               "(value)` or `", trait->name, ".", name, "(value)`");
    const Note notes[2] = {
        note_at(own->module->syntax, token_of(own->node, R_NAME)->span, "the type's own"),
        note_at(trait->module->syntax, trait->at->span, "the trait that gives another")};
    diagnose(c->syntax, with_notes(c->arena, (Problem){.span = at->span, .text = text}, notes, 2));
    return own;
}
