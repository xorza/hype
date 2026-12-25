#include "inference.h"
#include "instance.h"
#include "traits.h"
#include <string.h>

Function *named_method(Function *list, const char *name) {
    for (Function *f = list; f; f = f->next_method) {
        if (equals(spelling(&f->module->syntax, token_of(f->node, R_NAME)), name)) {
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
    const Selection selected = select_impl(c->arena, &goal);
    if (selected.kind != MISSING || selected.reason == CLOSE_ARGUMENT) {
        return true;
    }
    if (args.count > 1) {
        for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
            const Type pattern = impl->header.args.args[0].type;
            if (pattern.kind == TYPE_PARAM) {
                return true;
            }
            if (pattern.kind == owner.kind &&
                (!record_if_any(owner) ||
                 (record_if_any(pattern) && record_of(owner)->item == record_of(pattern)->item))) {
                return true;
            }
        }
    }
    return false;
}
static Function *lookup_method(Checker *c, Type owner, const Token *at, const Bound *b) {
    if (owner.kind == UNKNOWN || owner.kind == NEVER ||
        (owner.kind == ARRAY_TYPE && !element_if_any(owner))) {
        return NULL;
    }
    const char *name = copy_text(c->arena, spelling(c->syntax, at));
    Function *found = NULL;
    const bool bounded = b != NULL;
    const Scope *scope = c->module->scope;
    for (size_t i = 0; bounded ? b != NULL : i < scope->capacity; ++i) {
        Trait *trait = NULL;
        if (bounded) {
            trait = b->trait;
            b = b->next;
        } else {
            const Item *item = &scope->slots[i];
            if (!item->node || item->node->kind != N_TRAIT) {
                continue;
            }
            trait = item->value.trait;
        }
        Function *f = method_of(trait, name);
        if (!f || f == found || (!bounded && !candidate(c, trait, owner))) {
            continue;
        }
        if (found) {
            const Item *one = found->trait->item, *other = trait->item;
            if (one->module == other->module && one->at->span.start > other->at->span.start) {
                const Item *swap = one;
                one = other;
                other = swap;
            }
            Note *note = NEW(c->arena, Note, 1);
            *note = (Note){&other->module->syntax.file, other->at->span, "another"};
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = combine(c->arena,
                                               combine(c->arena, "two traits give `", name,
                                                       "`: name the one called, `Trait."),
                                               name, "(value)`"),
                               .note_file = &one->module->syntax.file,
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

bool possible_method(Checker *c, Type owner, const Token *at) {
    if (!owner.variable) {
        return false;
    }
    if (owner.kind == TYPE_PARAM) {
        return true;
    }
    const Scope *scope = c->module->scope;
    const char *name = copy_text(c->arena, spelling(c->syntax, at));
    for (size_t i = 0; i < scope->capacity; ++i) {
        const Item *item = &scope->slots[i];
        if (!item->node || item->node->kind != N_TRAIT || !method_of(item->value.trait, name)) {
            continue;
        }
        for (const Implementation *impl = item->value.trait->impls; impl; impl = impl->next) {
            Type pattern = impl->header.args.args[0].type;
            if (could_be(pattern, owner)) {
                return true;
            }
        }
    }
    return false;
}
Function *bound_method(Checker *c, Type owner, const Token *at) {
    const Bound *bounds = bounds_of(c, owner);
    return bounds ? lookup_method(c, owner, at, bounds) : NULL;
}

Function *trait_method(Checker *c, Type owner, const Token *at) {
    return owner.kind == TYPE_PARAM ? bound_method(c, owner, at)
                                    : lookup_method(c, owner, at, NULL);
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
    if (chosen.kind == BUILT_IN && f->trait->lang == LI_PARSE) {
        Checked *checked = f->trait->checked;
        const Item *number = checked->lang.items[LI_PARSE_NUMBER];
        if (number) {
            Function *parse = number->value.function;
            signature(checked, parse);
            if (!parse->invalid && parse->generics.count == 1) {
                Generics args = fresh_arguments(arena, parse->generics);
                args.args[0] = all.args[0];
                return function_instance(arena, parse, args);
            }
        }
    }
    if (!chosen.impl) {
        return instance;
    }
    const char *name = copy_text(arena, spelling(&f->module->syntax, token_of(f->node, R_NAME)));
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
    const char *name = copy_text(c->arena, spelling(c->syntax, at));
    if (owner.kind == DYN_TYPE) {
        for (const Bound *b = bound_if_any(owner); b; b = b->next) {
            Function *method = method_of(b->trait, name);
            if (method) {
                return method;
            }
        }
        return NULL;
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
    const char *id = record_if_any(owner) ? record_of(owner)->item->name : owner.name;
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
    *other = (Note){&trait->module->syntax.file, trait->at->span, "the trait that gives another"};
    diagnose(c->syntax, (Problem){.span = at->span,
                                  .text = msg.data,
                                  .note_file = &own->module->syntax.file,
                                  .note_span = token_of(own->node, R_NAME)->span,
                                  .note = "the type's own",
                                  .more_notes = other,
                                  .note_count = 1});
    return own;
}
