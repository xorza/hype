#include "method.h"
#include "base/arena.h"
#include "instance.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/on_demand.h"
#include "solve.h"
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
