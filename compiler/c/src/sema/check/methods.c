#include "methods.h"
#include "base/arena.h"
#include "comptime.h"
#include "manifest/manifest.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/constant.h"
#include "sema/resolve/effects.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/made_functions.h"
#include "sema/resolve/marker_kind.h"
#include "sema/resolve/member_constant.h"
#include "sema/resolve/named_values.h"
#include "sema/resolve/path.h"
#include "sema/resolve/refusals.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/traits.h"
#include "sema/resolve/type_name.h"
#include "sema/resolve/type_read.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <stdlib.h>

Function *method_named(const Checked *checked, Type type, const char *name) {
    Function *f = associated_item(checked, type, name);
    return f && !f->constant ? f : NULL;
}
void enqueue_instance(Checked *checked, Function *f) {
    ++checked->instance_count;
    enqueue(checked, f);
}
static bool builtin_header(Type type, Generics g, ImplMark mark) {
    if (mark.kind == NUMBERS_IMPL) {
        return type.kind == TYPE_PARAM && g.count == 1 && parameter_if_any(type) == g.params[0];
    }
    switch (type.kind) {
    case BOOLEAN:
    case CHARACTER:
    case STR_TYPE:
        return !g.count;
    case SLICE_TYPE:
    case RAW_PTR:
    case MUT_PTR:
        return g.count == 1 && element_of(type)->kind == TYPE_PARAM &&
               parameter_if_any(*element_of(type)) == g.params[0];
    case ARRAY_TYPE:
        return g.count == 2 && element_of(type)->kind == TYPE_PARAM &&
               parameter_if_any(*element_of(type)) == g.params[0] &&
               parameter_if_any(type) == g.params[1];
    default:
        return false;
    }
}
// Whether a constant of an `impl` block is a name for a type, which is told of.
static bool names_type(Checker *c, const Node *n) {
    if (child(n, R_TY) || !starts_type(c, required(n, R_VALUE))) {
        return false;
    }
    type_named_in_body(c, token_of(n, R_NAME)->span);
    return true;
}
static bool methods(Checker *c, const Node *block, ImplMark mark) {
    const Node *trait = child(block, R_IMPLEMENTED);
    const bool brought = is_brought(c->module->scope->package);
    if (trait) {
        return implement(c, block);
    }
    no_impl_effects(c, block);
    const Node *ty = required(block, R_TY);
    const bool builtin = mark.kind != UNMARKED_IMPL;
    c->generics = parameters(c, (Generics){0}, block);
    read_bounds(c, c->generics, 0);
    c->reading_header = true;
    c->indirect = true;
    const Node *base = ty->kind == N_GENERIC ? required(ty, R_BASE) : ty;
    const Item *target = read_module_path(c->module, base).item;
    Trait *effect = target && target->node->kind == N_EFFECT ? target->value.trait : NULL;
    const bool own = target && target->module == c->module &&
                     (target->node->kind == N_STRUCT || target->node->kind == N_ENUM);
    // One of no type of the module is refused, whatever values it names.
    KeptNames names = {0};
    c->kept = own ? NULL : &names;
    Type owner = {0};
    if (!effect) {
        owner = right_whole(declared_as(c, ty, type_expression, &c->checked->named.in_headers));
    }
    c->kept = NULL;
    const Node *early = names.associated ? names.associated : names.member;
    const bool named = (owner.kind == STRUCT_TYPE || owner.kind == ENUM_TYPE) &&
                       named_record(owner)->item->module == c->module;
    if ((named || early) && !taken_in_header(c, early ? early : ty, owner, names)) {
        owner = unknown_type();
    }
    c->indirect = false;
    c->reading_header = false;
    if (tag_of(block, R_SAFETY) == V_UNSAFE) {
        unsafe_impl_of_safe(c, block);
    }
    if (effect) {
        if (ty->kind == N_GENERIC) {
            wrong_generic_count(c, ty, target->name, 0, 0, node_count(child(ty, R_ARGS)));
            return false;
        }
        if (c->generics.count) {
            check_error(c, ty,
                        "an `impl` block of an effect takes no generic parameters: each of its "
                        "functions has its own");
            return false;
        }
    } else if (owner.kind == UNKNOWN) {
        return false;
    }
    if (owner.kind == TUPLE_TYPE) {
        impl_of_tuple(c, ty);
        return false;
    }
    if (!effect && !record_if_any(owner) && !builtin) {
        check_error(c, ty,
                    COMBINE(c->arena, "`", owner.name,
                            "` takes a method through a trait alone: an `impl` block with no trait "
                            "is for a struct or an enum of its own module"));
        return false;
    }
    const Item *item = effect                 ? effect->item
                       : record_if_any(owner) ? named_record(owner)->item
                                              : NULL;
    if (item && mark.kind == BUILTIN_IMPL) {
        check_error(c, ty,
                    "`@lang` marks a block of a built-in type: the functions of a struct, an enum "
                    "or an effect are in a block with no marker");
        return false;
    }
    if (builtin && c->module->scope->package != c->checked->program->library[LIBRARY_CORE]) {
        check_error(
            c, ty,
            "`@lang` marks a block of a built-in type in `hype.core` alone: another package "
            "gives the type a method through a trait");
        return false;
    }
    if (builtin && !builtin_header(owner, c->generics, mark)) {
        check_error(
            c, ty,
            "a block marked `@lang` is of `bool`, `char`, `Str`, `[T]`, `Array<T, N>`, `*T` or "
            "`*mut T`, with the type's own parameters alone, and one marked `@lang(number)`, "
            "`@lang(integer)` or `@lang(float)` of its one parameter");
        return false;
    }
    if (item && c->module != item->module) {
        diagnose(c->syntax,
                 with_note(c->syntax->arena,
                           (Problem){.span = span_of(ty),
                                     .text = COMBINE(
                                         c->arena,
                                         "the functions of a type or an effect are written in "
                                         "the module that declares it, and `",
                                         item->name, "` is declared in another")},
                           note_at(item->module->syntax, item->at->span, "declared here")));
        return false;
    }
    Generics used = fresh_arguments(c->arena, c->generics);
    infer(used, owner, owner);
    if (!check_impl_parameters(c, used)) {
        return false;
    }
    Record *record = NULL;
    if (!effect && item) {
        record = item->value.record;
        if (!record) {
            abort();
        }
    }
    Function **head = effect   ? &effect->functions
                      : record ? &record->methods
                               : &c->checked->builtin_methods;
    make_functions(c, block, owner);
    const char *owner_name = item ? item->name : owner.kind == ARRAY_TYPE ? "Array" : owner.name;
    for (const Node *n = child(block, R_ITEMS); n; n = n->next) {
        if (n->kind != N_FN && n->kind != N_COMPTIME_LET) {
            continue;
        }
        const Token *at = token_of(n, R_NAME);
        const char *name = token_text(c->syntax, at);
        if (!check_member(c->syntax, n, name)) {
            continue;
        }
        // Whether nothing else has the name.
        bool is_free = true;
        if (record && item->node->kind == N_ENUM) {
            const Node *v = child(item->node, R_VARIANTS);
            while (v && !equals(spelling(c->syntax, token_of(v, R_NAME)), name)) {
                v = v->next;
            }
            if (v) {
                redeclared(c->syntax, at, name, token_of(v, R_NAME));
                is_free = false;
            }
        }
        const Function *old = effect ? named_method(effect->functions, name)
                              : mark.kind == NUMBERS_IMPL
                                  ? number_item(c->checked, mark.numbers, name)
                                  : associated_item(c->checked, owner, name);
        if (!old && effect) {
            old = method_of(effect, name);
        }
        if (old) {
            redeclared_in(c->syntax, at, name, old->module->syntax, token_of(old->node, R_NAME));
            is_free = false;
        }
        Function *f = NEW(c->arena, Function, 1);
        *f = (Function){.index = SIZE_MAX,
                        .name = COMBINE(c->arena, owner_name, ".", name),
                        .generics = c->generics,
                        .impl_count = c->generics.count,
                        .package = c->module->scope->package,
                        .module = c->module,
                        .owner = owner,
                        .numbers = mark.numbers,
                        .effect_owner = effect,
                        .node = n,
                        .next_method = *head};
        if (n->kind == N_COMPTIME_LET) {
            if (names_type(c, n)) {
                if (is_free) {
                    *head = f;
                }
                continue;
            }
            f->result = unknown_type();
            f->qualified = qualified_name(c->arena, c->checked, c->module, f->name);
            f->constant = constant_definition(c, n, at, f->name);
            f->constant->function = f;
        }
        if (is_free) {
            *head = f;
        }
        if (!brought) {
            enqueue(c->checked, f);
        }
    }
    return true;
}
void missing_body(Syntax *syntax, const Node *n) {
    diagnose(syntax,
             (Problem){.span = token_of(n, R_NAME)->span, .text = "this function has no body"});
}
static bool marked_bodiless(const Syntax *s, const Node *f) {
    for (const Node *a = child(f, R_ATTRIBUTES); a; a = a->next) {
        const MarkerKind kind = marker_kind(s, a);
        if (kind == MARK_INTRINSIC || kind == MARK_INSTRUCTION) {
            return true;
        }
    }
    return false;
}
// A function of a block whose type or trait is wrong, which no other check reads.
typedef struct LoneFunction LoneFunction;
struct LoneFunction {
    Module *module;
    const Node *node;
    LoneFunction *next;
};
void check_lone_functions(Checked *checked) {
    for (const LoneFunction *f = checked->lone_functions; f; f = f->next) {
        if (tag_of(f->node, R_SAFETY) == V_UNSAFE || tag_of(f->node, R_STAGE) == V_GPU) {
            check_unsafe(f->module, token_of(f->node, R_NAME)->span);
        }
        if (!child(f->node, R_BODY) && !marked_bodiless(f->module->syntax, f->node)) {
            missing_body(f->module->syntax, f->node);
        }
    }
}
static void impl_items(Checker *c, const Node *block) {
    const bool of_trait = child(block, R_IMPLEMENTED) != NULL;
    const ImplMark mark = impl_mark(c->syntax, block, &(const Node *){NULL});
    if (mark.kind == INVALID_IMPL) {
        return;
    }
    const bool resolved = methods(c, block, mark);
    c->impl_unread = !resolved;
    if (!resolved && !of_trait) {
        make_functions(c, block, unknown_type());
    }
    for (const Node *item = child(block, R_ITEMS); item; item = item->next) {
        if (!resolved && of_trait && (item->kind == N_ASSOC_TYPE || item->kind == N_FN) &&
            repeated_member(c, block, item)) {
            continue;
        }
        if (!resolved && !of_trait && (item->kind == N_FN || item->kind == N_COMPTIME_LET) &&
            !check_member(c->syntax, item, token_text(c->syntax, token_of(item, R_NAME)))) {
            continue;
        }
        if (!resolved && !of_trait && item->kind == N_COMPTIME_LET && names_type(c, item)) {
            continue;
        }
        if (item->kind == N_TEST) {
            nested_test(c, item);
        } else if (item->kind == N_FN) {
            // Bounds and effects do not need the type of Self. Read them even
            // when there will be no signature to check.
            if (!resolved) {
                Generics args = parameters(c, c->generics, item);
                read_bounds(c, args, c->generics.count);
                Function f = {.node = item, .module = c->module};
                read_effects(c, &f);
                LoneFunction *lone = NEW(c->arena, LoneFunction, 1);
                *lone = (LoneFunction){
                    .module = c->module, .node = item, .next = c->checked->lone_functions};
                c->checked->lone_functions = lone;
            }
        } else if (of_trait && item->kind != N_ASSOC_TYPE) {
            check_error(
                c, item,
                "an impl of a trait holds the functions and the associated types of the trait");
        } else if (!of_trait && item->kind != N_COMPTIME_LET && item->kind != N_COMPTIME) {
            check_error(c, item,
                        "an `impl` block of no trait holds functions and `comptime` values alone");
        }
    }
    c->impl_unread = false;
}
static void collect_test(Checker *c, Package *p, const Node *n) {
    place_markers(c->syntax, n, c->module->root);
    const Token *at = token_of(n, R_NAME);
    const char *name = token_text(c->syntax, at);
    for (const Node *old = child(c->module->root, R_ITEMS); old != n; old = old->next) {
        if (old->kind == N_TEST && equals(spelling(c->syntax, token_of(old, R_NAME)), name)) {
            redeclared(c->syntax, at, name, token_of(old, R_NAME));
            return;
        }
    }
    Function *test = NEW(c->arena, Function, 1);
    *test = (Function){
        .name = COMBINE(c->arena, "\"", name, "\""), .package = p, .module = c->module, .node = n};
    enqueue(c->checked, test);
}
static void collect_item(const Checker *c, const Package *p, const Node *n) {
    const Item *item = item_named(c->module, token_text(c->syntax, token_of(n, R_NAME)));
    if (!item || item->node != n) {
        return;
    }
    if (n->kind != N_COMPTIME_LET) {
        if (!is_brought(p)) {
            enqueue(c->checked, item->value.function);
        }
        return;
    }
    // The value of an option that is set is the program's own.
    if ((!is_brought(p) || item->value.constant->setting) && !type_name(item)) {
        collect_constant(c->checked, item);
    }
}
void collect_functions(Checker *c) {
    for (Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->module = m;
            c->syntax = m->syntax;
            for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
                if (n->kind == N_TRAIT || n->kind == N_EFFECT || n->kind == N_STRUCT ||
                    n->kind == N_ENUM) {
                    const Item *item = item_named(m, token_text(c->syntax, token_of(n, R_NAME)));
                    if (!item || item->node != n) {
                        continue;
                    }
                    if (n->kind == N_TRAIT || n->kind == N_EFFECT) {
                        trait_items(c, item->value.trait);
                    } else {
                        if (n->kind == N_STRUCT) {
                            declare_defaults(c, item->value.record);
                        }
                        derive(c, item);
                    }
                } else if (n->kind == N_TEST && !is_brought(p)) {
                    collect_test(c, p, n);
                } else if (n->kind == N_COMPTIME_CHECK && !is_brought(p)) {
                    collect_constant(c->checked,
                                     constant_definition(c, n, token_of(n, R_NAME), "_")->item);
                } else if (n->kind == N_IMPL) {
                    impl_items(c, n);
                    c->generics = (Generics){0};
                } else if (n->kind == N_FN || n->kind == N_EXTERN_LET ||
                           n->kind == N_COMPTIME_LET) {
                    collect_item(c, p, n);
                }
            }
        }
    }
}
