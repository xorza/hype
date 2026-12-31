#include "dispatch.h"
#include "base/arena.h"
#include "inference.h"
#include "methods.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/brought.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/declare.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/traits.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

Function *named_method(Function *list, const char *name) {
    for (Function *f = list; f; f = f->next_method) {
        if (equals(spelling(f->module->syntax, token_of(f->node, R_NAME)), name)) {
            return f;
        }
    }
    return NULL;
}
Function *method_of(const Trait *trait, const char *name) {
    return named_method(trait->methods, name);
}
static bool candidate(Checker *c, Trait *trait, Type owner) {
    Generics args = fresh_arguments(c->arena, trait->generics);
    for (size_t i = 0; i < args.count; ++i) {
        args.args[i].type = owner;
    }
    const Bound goal = {.trait = trait, .args = args};
    if (builtin_trait(&goal) ||
        (trait->lang == LI_INTO_ITERATOR && select_impl(c->arena, &goal).kind == BUILT_IN)) {
        return true;
    }
    // Method lookup matches only the receiver. The call reports the bounds
    // of the chosen impl once its arguments are known.
    for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
        const Type pattern = impl->header.args.args[0].type;
        if (pattern.kind == TYPE_PARAM || pattern.kind == owner.kind) {
            Generics given = fresh_arguments(c->arena, impl->generics);
            infer(given, pattern, owner);
            if (same_type(substitute(c->arena, given, pattern), owner)) {
                return true;
            }
        }
    }
    return false;
}
Brought traits_brought(Checker *c, Type owner, const Token *at) {
    Brought found = {0};
    if (owner.kind == TYPE_PARAM || owner.kind == DYN_TYPE) {
        // It has the functions of its bounds, whatever the file names.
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
                    candidate(c, item->value.trait, owner)) {
                    add_brought(c->arena, &found, of, m, item->name);
                }
            }
        }
    }
    return found;
}
static Function *lookup_method(Checker *c, Type owner, const Token *at, const Bound *b) {
    if (owner.kind == UNKNOWN || owner.kind == NEVER ||
        (owner.kind == ARRAY_TYPE && !element_if_any(owner))) {
        return NULL;
    }
    const char *name = token_text(c->syntax, at);
    Function *found = NULL;
    const bool bounded = b != NULL;
    const Bound *giving = NULL;
    const Scope *scope = c->module->scope;
    for (size_t i = 0; bounded ? b != NULL : i < scope->trait_count; ++i) {
        Trait *trait = NULL;
        if (bounded) {
            trait = b->trait;
            // One that states other types beside is no other bound.
            const bool is_same =
                found && giving->trait == trait && same_arguments(giving->args, b->args);
            const Bound *of = b;
            b = b->next;
            if (is_same) {
                continue;
            }
            giving = found ? giving : of;
        } else {
            trait = scope->traits[i];
        }
        Function *f = method_of(trait, name);
        // Two bounds by one trait differ in their arguments, and which is meant is not known.
        if (!f || (!bounded && (f == found || !candidate(c, trait, owner)))) {
            continue;
        }
        if (found) {
            const Item *one = found->trait->item, *other = trait->item;
            Note *note = NEW(c->arena, Note, 1);
            *note = (Note){
                .file = &other->module->syntax->file, .span = other->at->span, .text = "another"};
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = combine(c->arena,
                                               combine(c->arena, "two traits give `", name,
                                                       "`: name the one called, `Trait."),
                                               name, "(value)`"),
                               .note_file = &one->module->syntax->file,
                               .note_span = one->at->span,
                               .note = "one trait that gives it",
                               .more_notes = note,
                               .note_count = 1});
            break;
        }
        found = f;
    }
    return found;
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
            if (own.kind == UNKNOWN || !could_be(owner, own)) {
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
bool possible_method(Checker *c, Type owner, const Token *at) {
    return owner.open &&
           (owner.kind == TYPE_PARAM || fitting_impls(c, owner, at).first.kind != UNKNOWN);
}
Function *bound_method(Checker *c, Type owner, const Token *at) {
    const Bound *bounds = bounds_of(c, owner);
    return bounds ? lookup_method(c, owner, at, bounds) : NULL;
}

static Function *trait_method(Checker *c, Type owner, const Token *at) {
    return owner.kind == TYPE_PARAM ? bound_method(c, owner, at)
                                    : lookup_method(c, owner, at, NULL);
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

Function *resolve_method(Arena *arena, Function *instance) {
    if (!instance->trait || !instance->origin) {
        return instance;
    }
    Function *f = instance->origin;
    const Generics all = instance->generics;
    Bound goal = {.trait = f->trait, .args = all};
    goal.args.count = f->impl_count;
    const Selection chosen = select_impl(arena, &goal);
    const Lang trait = f->trait->lang;
    if (chosen.kind == BUILT_IN && (trait == LI_PARSE || trait == LI_HASH)) {
        Checked *checked = f->trait->checked;
        const Item *number =
            checked->lang.items[trait == LI_PARSE ? LI_PARSE_NUMBER : LI_HASH_NUMBER];
        if (number) {
            Function *own = number->value.function;
            signature(checked, own);
            if (!own->invalid && own->generics.count == 1) {
                Generics args = fresh_arguments(arena, own->generics);
                args.args[0] = all.args[0];
                return function_instance(arena, own, args);
            }
        }
    }
    if (!chosen.impl) {
        return instance;
    }
    const char *name = copy_text(arena, spelling(f->module->syntax, token_of(f->node, R_NAME)));
    Function *method = named_method(chosen.impl->methods, name);
    if (!method) {
        instance->default_of = chosen.impl;
        if (f->index == SIZE_MAX && child(f->node, R_BODY)) {
            enqueue(f->trait->checked, f);
        }
        return instance;
    }
    signature(f->trait->checked, method);
    if (method->invalid ||
        method->generics.count - method->impl_count != all.count - f->impl_count) {
        return instance;
    }
    Generics args = fresh_arguments(arena, method->generics);
    for (size_t i = 0; i < chosen.args.count; ++i) {
        args.args[i] = chosen.args.args[i];
    }
    for (size_t i = 0; i < all.count - f->impl_count; ++i) {
        args.args[chosen.args.count + i] = all.args[f->impl_count + i];
    }
    return function_instance(arena, method, args);
}
Function *receiver_method(Checker *c, Type owner, const Token *at) {
    const char *name = token_text(c->syntax, at);
    if (owner.kind == DYN_TYPE) {
        return lookup_method(c, owner, at, object_bound(owner));
    }
    Function *method = bound_method(c, owner, at);
    if (method || owner.kind == TYPE_PARAM) {
        return method;
    }
    Function *own = method_named(c->checked, owner, name);
    method = trait_method(c, owner, at);
    if (!method) {
        return own;
    }
    if (!own || !visible_from(c->module, own->module, own->node)) {
        return method;
    }
    const Item *trait = method->trait->item;
    const char *id = record_if_any(owner) ? named_record(owner)->item->name : owner.name;
    Buffer msg = {.arena = c->arena};
    const char *parts[] = {"`",
                           id,
                           "` has its own `",
                           name,
                           "`, and `",
                           trait->name,
                           "` gives it one: name the one called, `",
                           id,
                           ".",
                           name,
                           "(value)` or `",
                           trait->name,
                           ".",
                           name,
                           "(value)`"};
    for (size_t i = 0; i < sizeof parts / sizeof *parts; ++i) {
        write_string(&msg, parts[i]);
    }
    repeat(&msg, 0, 1);
    Note *other = NEW(c->arena, Note, 1);
    *other = (Note){.file = &trait->module->syntax->file,
                    .span = trait->at->span,
                    .text = "the trait that gives another"};
    diagnose(c->syntax, (Problem){.span = at->span,
                                  .text = msg.data,
                                  .note_file = &own->module->syntax->file,
                                  .note_span = token_of(own->node, R_NAME)->span,
                                  .note = "the type's own",
                                  .more_notes = other,
                                  .note_count = 1});
    return own;
}
