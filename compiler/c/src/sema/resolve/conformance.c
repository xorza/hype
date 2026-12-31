#include "conformance.h"
#include "base/arena.h"
#include "checker.h"
#include "declare.h"
#include "generics.h"
#include "scope.h"
#include "sema/check/dispatch.h"
#include "sema/check/effects.h"
#include "sema/check/expr.h"
#include "sema/check/inference.h"
#include "sema/check/methods.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/associated.h"
#include "sema/types/callable.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/regions.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/variance.h"
#include "source/source.h"
#include "source/text.h"
#include "sources.h"
#include "stated_types.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include <assert.h>

static void trait_error(Checker *c, const Trait *trait, Span at, const char *message) {
    const Item *item = trait->item;
    diagnose(c->syntax, (Problem){.span = at,
                                  .text = message,
                                  .note_file = &item->module->syntax->file,
                                  .note_span = item->at->span,
                                  .note = is_effect(trait) ? "the effect is declared here"
                                                           : "the trait is declared here"});
}
static void check_copy(Checker *c, const Implementation *impl) {
    const Node *at = impl->header.at;
    const Type type = impl->header.args.args[0].type;
    const Record *record = whole_record(type);
    if (!record || !record->item) {
        check_error(
            c, at,
            combine(c->arena,
                    "`Copy` is implemented for a struct or an enum: the language decides whether `",
                    type.name, "` is copied"));
        return;
    }
    if (must_close(type)) {
        check_error(c, at,
                    combine(c->arena, "`", type.name,
                            "` is must-close, and a must-close value is not copied"));
        return;
    }
    if (has_destructor(type)) {
        check_error(c, at,
                    combine(c->arena, "`", type.name, "` has a destructor, so it is not copied"));
        return;
    }
    const size_t count = record->derived ? record->derived->count : record->count;
    for (size_t i = 0; i < count; ++i) {
        const Member *field = record->derived ? &record->derived->members[i] : &record->members[i];
        Type held = field->type;
        if (record->derived) {
            held = substitute(c->arena, record->generics, held);
        }
        if (held.kind != UNKNOWN && !copyable(held)) {
            diagnose(c->syntax,
                     (Problem){
                         .span = span_of(at),
                         .text = combine(c->arena,
                                         "`Copy` is implemented where every field is copied, and `",
                                         held.name, "` is not"),
                         .note_file = &record->item->module->syntax->file,
                         .note_span = span_of(required(field->declaration, R_NAME)),
                         .note = "this field"});
        }
    }
}
static bool permitted(const Implementation *impl) {
    const Bound *header = &impl->header;
    if (header->trait->item->module == impl->module) {
        return true;
    }
    for (size_t i = 0; i < header->args.count; ++i) {
        if (i && header->args.params[i]->node->kind == N_VALUE_PARAM) {
            continue;
        }
        Type type = header->args.args[i].type;
        while (reference(type)) {
            assert(element_if_any(type));
            type = *element_of(type);
        }
        if (type.kind == TYPE_PARAM) {
            return false;
        }
        if (record_if_any(type) && named_record(type)->item &&
            named_record(type)->item->module == impl->module) {
            return true;
        }
    }
    return false;
}
static bool allowed(Checker *c, const Implementation *impl) {
    const Bound *header = &impl->header;
    const Trait *trait = header->trait;
    const Node *at = header->at;
    if (!permitted(impl)) {
        trait_error(c, trait, span_of(at),
                    "an impl of a trait is written in the module of the trait, or of a struct or "
                    "an enum its header names before any bare parameter");
        return false;
    }
    Generics used = fresh_arguments(c->arena, impl->generics);
    infer_arguments(used, header->args, header->args);
    if (!check_impl_parameters(c, used)) {
        return false;
    }
    if (builtin_overlap(impl)) {
        check_error(c, at,
                    combine(c->arena, "this impl of `", bound_name(c->arena, header),
                            "` fits a number or a `bool`, which has the trait from the language"));
        return false;
    }
    return true;
}
static void check_overlap(Checker *c, const Implementation *impl) {
    const Bound *header = &impl->header;
    const Trait *trait = header->trait;
    if (wrong_value_type(trait->generics)) {
        return;
    }
    const Type owner = header->args.args[0].type;
    for (const Implementation *other = trait->impls; other; other = other->next) {
        const Type peer = other->header.args.args[0].type;
        if (record_if_any(owner) && record_if_any(peer) &&
            named_record(owner)->item != named_record(peer)->item) {
            continue;
        }
        if (overlapping_headers(c->arena, other, impl)) {
            diagnose(
                c->syntax,
                (Problem){.span = span_of(header->at),
                          .text = combine(c->arena, "this impl of `", bound_name(c->arena, header),
                                          "` overlaps another: some type fits both"),
                          .note_file = &other->module->syntax->file,
                          .note_span = span_of(other->header.at),
                          .note = "the other impl"});
            break;
        }
    }
}
static bool already_iterates(Checker *c, const Implementation *impl) {
    const Bound *header = &impl->header;
    const Node *at = header->at;
    const Item *iterator = c->checked->lang.items[LI_ITERATOR];
    if (header->args.count == 1 && iterator && iterator->value.trait &&
        iterator->value.trait->generics.count == 1) {
        for (const Implementation *it = iterator->value.trait->impls; it; it = it->next) {
            if (overlapping_headers(c->arena, it, impl)) {
                diagnose(
                    c->syntax,
                    (Problem){
                        .span = span_of(at),
                        .text = "this impl of `IntoIterator` fits an iterator, which is made one "
                                "by itself: another way through its values is a method with a name",
                        .note_file = &it->module->syntax->file,
                        .note_span = span_of(it->header.at),
                        .note = "it is an iterator by this"});
                return true;
            }
        }
    }
    return false;
}

static void insert_impl(Checker *c, Implementation *impl) {
    Trait *trait = impl->header.trait;
    if (impl->module->scope->package->role != ROLE_EMBEDDED) {
        check_overlap(c, impl);
    }
    *trait->impl_tail = impl;
    trait->impl_tail = &impl->next;
    trait->solutions = NULL;
    const Type owner = impl->header.args.args[0].type;
    if (trait->lang == LI_DESTROY && record_if_any(owner) && named_record(owner)->item) {
        named_record(owner)->item->value.record->has_destructor = true;
    }
}

// A declaration inside a rejected impl is still read, but cannot satisfy a bound.
static void reject_impl(Implementation **link) {
    Implementation *impl = *link;
    for (Association *a = impl->associated; a; a = a->next) {
        (void)impl_type(impl, a);
    }
    *link = impl->next_block;
}
void resolve_impls(Checker *c) {
    Implementation **link = &c->checked->blocks;
    while (*link) {
        Implementation *impl = *link;
        c->module = impl->module;
        c->syntax = impl->module->syntax;
        if (impl->module->scope->package->role != ROLE_EMBEDDED && !allowed(c, impl)) {
            reject_impl(link);
            continue;
        }
        if (impl->header.trait->lang != LI_INTO_ITERATOR) {
            insert_impl(c, impl);
        }
        link = &impl->next_block;
    }

    // Every Iterator also implements IntoIterator, including those written later.
    link = &c->checked->blocks;
    while (*link) {
        Implementation *impl = *link;
        if (impl->header.trait->lang == LI_INTO_ITERATOR) {
            c->module = impl->module;
            c->syntax = impl->module->syntax;
            if (impl->module->scope->package->role != ROLE_EMBEDDED && already_iterates(c, impl)) {
                reject_impl(link);
                continue;
            }
            insert_impl(c, impl);
        }
        link = &impl->next_block;
    }
    c->checked->block_tail = link;
}

// The impl's parameter that an argument of its header is.
static const Parameter *header_parameter(Generics own, const Argument *arg) {
    const Parameter *p = arg->symbol ? arg->symbol : parameter_if_any(arg->type);
    return p && p->index < own.count && own.params[p->index] == p ? p : NULL;
}
static void destructor_error(Checker *c, const Node *at, const Item *owner, const char *text) {
    diagnose(c->syntax, (Problem){.span = span_of(at),
                                  .text = text,
                                  .note_file = &owner->module->syntax->file,
                                  .note_span = token_of(owner->node, R_NAME)->span,
                                  .note = "declared here"});
}
// No call asks what a destructor does where a value ends, so it is one of every value of its type:
// each argument is a parameter of its own, written once, which asks no more than the type's does.
static void check_destructor(Checker *c, const Implementation *impl, Type type) {
    const Item *item = named_record(type)->item;
    const Generics given = named_record(type)->generics;
    const Generics declared = item->value.record->generics;
    const char *every = combine(c->arena, "a destructor runs for every `", item->name, "`, ");
    Generics own = fresh_arguments(c->arena, impl->generics);
    const Node *written = required(impl->node, R_TY);
    const Node *arg = written->kind == N_GENERIC ? child(written, R_ARGS) : NULL;
    for (size_t i = 0; i < declared.count; ++i) {
        const Parameter *mine = header_parameter(own, &given.args[i]);
        if (!mine || own.args[mine->index].type.kind != UNKNOWN) {
            check_error(c, arg ? arg : written,
                        combine(c->arena, every,
                                "so each argument here is a parameter of the impl's, ",
                                "written once"));
            return;
        }
        own.args[mine->index] = declared.args[i];
        const Parameter *asked = declared.params[i];
        if ((asked->unsized && !mine->unsized) || (asked->must_close && !mine->must_close)) {
            const char *text =
                combine(c->arena, every, "so this parameter is marked as the one of `", item->name);
            destructor_error(c, mine->node, item, combine(c->arena, text, "` is", ""));
            return;
        }
        arg = arg ? arg->next : NULL;
    }
    for (size_t i = 0; i < own.count; ++i) {
        for (const Bound *bound = own.params[i]->bounds; bound; bound = bound->next) {
            const Bound need = asked_by(c->arena, bound, own);
            const Type of = need.args.args[0].type;
            if (of.kind == TYPE_PARAM && type_parameter(of)->unread_bound) {
                // What the type states may be what is wrong with a bound of its own.
                continue;
            }
            if (select_bound(c->arena, &need).kind == MISSING) {
                const char *text = combine(c->arena, every, "which does not state that `",
                                           bound->args.args[0].type.name);
                text = combine(c->arena, text, "` implements `", bound_name(c->arena, bound));
                destructor_error(c, bound->at, item, combine(c->arena, text, "`", ""));
                return;
            }
        }
    }
}

// Refuses an impl of a trait for a `dyn` that has it from what is behind it, and one for any type,
// a `dyn` too, of a trait whose `dyn` states a type: the impl's own and what is stated would be
// two.
static void check_object_impl(Checker *c, const Implementation *impl) {
    const Trait *trait = impl->header.trait;
    const Node *at = impl->header.at;
    const Type owner = impl->header.args.args[0].type;
    if (owner.kind == DYN_TYPE) {
        for (const Bound *b = object_bound(owner); b; b = b->next) {
            Implementation own = *impl;
            own.header.args = fresh_arguments(c->arena, impl->header.args);
            own.header.args.args[0].type = owner;
            for (size_t i = 1; b->trait == trait && i < own.header.args.count; ++i) {
                own.header.args.args[i] = b->args.args[i];
            }
            if (b->trait == trait && overlapping_headers(c->arena, impl, &own)) {
                const char *start = combine(c->arena, "`", owner.name, "` has `");
                const char *name = copy_text(c->arena, span_text(c->syntax, span_of(at)));
                check_error(c, at,
                            combine(c->arena, start, name,
                                    "` from what is behind it, and takes no impl of it"));
                return;
            }
        }
    } else if (owner.kind == TYPE_PARAM && type_parameter(owner)->unsized) {
        for (const Node *n = child(trait->item->node, R_ITEMS); n; n = n->next) {
            if (n->kind == N_ASSOC_TYPE && has_dyn(c, trait)) {
                const Text name = spelling(trait->item->module->syntax, token_of(n, R_NAME));
                const char *item = copy_text(c->arena, name);
                const char *start = combine(c->arena, "`", owner.name, "` may be a `dyn` ");
                const char *states = combine(c->arena, "of the trait, which states its own `", item,
                                             "`: a parameter with no `@unsized` is none");
                check_error(c, at, combine(c->arena, start, states, ""));
                return;
            }
        }
    }
}
static void check_destroy(Checker *c, const Implementation *impl) {
    const Type owner = impl->header.args.args[0].type;
    const Node *at = impl->header.at;
    if (owner.kind != STRUCT_TYPE && owner.kind != ENUM_TYPE) {
        check_error(
            c, at,
            combine(c->arena, "a destructor is a struct's or an enum's, not `", owner.name, "`'s"));
    } else if (must_close(owner)) {
        check_error(c, at,
                    combine(c->arena, "`", owner.name,
                            "` is must-close, so it has no destructor: it is closed by a call "
                            "written for it"));
    } else {
        check_destructor(c, impl, owner);
    }
}
static void check_header(Checker *c, const Implementation *impl) {
    const Bound *header = &impl->header;
    const Trait *trait = header->trait;
    const Node *at = header->at;
    const Type owner = header->args.args[0].type;
    const bool unsafe_impl = impl->node->kind == N_IMPL && tag_of(impl->node, R_SAFETY) == V_UNSAFE;
    if (unsafe_impl != (!is_effect(trait) && tag_of(trait->item->node, R_SAFETY) == V_UNSAFE)) {
        check_error(c, at,
                    unsafe_impl ? "an `unsafe impl` is of an `unsafe trait` alone"
                                : combine(c->arena, "`", trait->item->name,
                                          "` is an `unsafe trait`, implemented by an `unsafe "
                                          "impl`: no check finds that what it asks holds"));
    } else if ((trait->lang == LI_SEND || trait->lang == LI_SYNC) && owner.kind != STRUCT_TYPE &&
               owner.kind != ENUM_TYPE) {
        check_error(c, at,
                    combine(c->arena,
                            "`Send` and `Sync` are implemented for a struct or an enum: what `",
                            owner.name, "` holds says whether it is so"));
    } else if (unsafe_impl) {
        check_unsafe(c->module, span_of(at));
    }
    const Item *sync = c->checked->lang.items[LI_SYNC];
    if (is_effect(trait) && sync && sync->value.trait->generics.count == 1) {
        Bound share = goal_for(c->arena, sync->value.trait, owner);
        share.module = trait->item->module;
        share.at = trait->item->node;
        (void)check_requirement(c, at, &share);
    }
    if (trait->lang != LI_COPY && trait->lang != LI_DESTROY && must_close(owner) &&
        !trait->generics.params[0]->must_close) {
        const char *prefix = combine(c->arena, "`", owner.name, "` is must-close, and `");
        trait_error(c, trait, span_of(at),
                    combine(c->arena, prefix, trait->item->name,
                            "` takes none: a trait that does is marked `@must_close`"));
    }
    if (unsized(owner) && !trait->generics.params[0]->unsized) {
        const char *prefix = combine(c->arena, "`", owner.name, "` has no size of its own, and `");
        trait_error(c, trait, span_of(at),
                    combine(c->arena, prefix, trait->item->name,
                            "` takes no such type: a trait that does is marked `@unsized`"));
    }
    check_object_impl(c, impl);
    for (const Bound *s = trait->supers; s; s = s->next) {
        if (s->inherited) {
            continue;
        }
        const Bound need = asked_by(c->arena, s, header->args);
        (void)check_requirement(c, at, &need);
    }
    (void)satisfies_bounds(c, at, header->args, 1);
}
// Whether `bounds`, with what each builds on, say all that `asked` do, in whatever order: each
// trait by its arguments, and what is stated of it.
static bool say_all(Arena *arena, const Bound *bounds, const Bound *asked) {
    for (; asked; asked = asked->next) {
        const Bound *b = bounds;
        while (b && !(b->trait == asked->trait && same_arguments(b->args, asked->args))) {
            b = b->next;
        }
        if (!b) {
            return false;
        }
        for (size_t i = 0; i < asked->stated.count; ++i) {
            const Parameter *item = asked->stated.params[i];
            const Bound *s = next_giving(asked->trait->generics.params[0]->bounds, item);
            for (; s; s = next_giving(s->next, item)) {
                const Bound goal = asked_by(arena, s, asked->args);
                if (!same_type(stated_in(arena, bounds, &goal, item->node),
                               asked->stated.args[i].type)) {
                    return false;
                }
            }
        }
    }
    return true;
}
// `left` is of the trait, and `right` of the impl, whose arguments are `args`.
static bool same_bounds(Arena *arena, Generics args, const Parameter *left,
                        const Parameter *right) {
    Bound *put_in = NULL;
    Bound **tail = &put_in;
    for (const Bound *b = left->bounds; b; b = b->next) {
        Bound *copy = NEW(arena, Bound, 1);
        *copy = asked_by(arena, b, args);
        copy->next = NULL;
        *tail = copy;
        tail = &copy->next;
    }
    if (left->node->kind != right->node->kind || !say_all(arena, put_in, right->bounds) ||
        !say_all(arena, right->bounds, put_in)) {
        return false;
    }
    if (left->node->kind == N_VALUE_PARAM) {
        // What is wrong with the type of one is told of there.
        return left->invalid_bound || right->invalid_bound ||
               same_type(left->value_type, right->value_type);
    }
    return (!left->unsized || right->unsized) && (!left->must_close || right->must_close);
}
// Whether both take as many parameters, of either kind, and a `self` or none, whatever the types
// are.
static bool same_form(const Function *f, const Function *decl) {
    return f->arity == decl->arity && has_receiver(f) == has_receiver(decl) &&
           f->generics.count - f->impl_count == decl->generics.count - decl->impl_count;
}
static bool implements_signature(Arena *arena, Function *f, const Function *decl) {
    if (!same_form(f, decl)) {
        return false;
    }
    Generics g = fresh_arguments(arena, decl->generics);
    for (size_t i = 0; i < decl->impl_count; ++i) {
        g.args[i] = f->implementation->header.args.args[i];
    }
    for (size_t i = decl->impl_count; i < g.count; ++i) {
        g.args[i] = f->generics.args[f->impl_count + i - decl->impl_count];
    }
    for (size_t i = decl->impl_count; i < g.count; ++i) {
        if (!same_bounds(arena, g, g.params[i],
                         f->generics.params[f->impl_count + i - decl->impl_count])) {
            return false;
        }
    }
    if (wrong_value_type(f->generics)) {
        // What it takes and gives is not known with the type of each value parameter.
        f->unheld = true;
        return true;
    }
    const Type result = substitute(arena, g, decl->result);
    f->unheld = result.kind == UNKNOWN;
    for (size_t i = 0; i < f->arity; ++i) {
        f->unheld = f->unheld || substitute(arena, g, decl->params[i].type).kind == UNKNOWN;
    }
    if (result.kind != UNKNOWN) {
        if (!written_alike(result, f->result)) {
            return false;
        }
        f->result = result;
    }
    for (size_t i = 0; i < f->arity; ++i) {
        const Type ty = substitute(arena, g, decl->params[i].type);
        const Type actual = f->params[i].type;
        if (ty.kind != UNKNOWN) {
            if (!written_alike(ty, actual)) {
                return false;
            }
            f->params[i].type = ty;
        }
    }
    // An unresolved associated type leaves the body to the references it wrote.
    if (!f->unheld) {
        Contract *contract = NEW(arena, Contract, 1);
        *contract = (Contract){.declaration = decl, .arguments = g};
        f->contract = contract;
    }
    return true;
}
static bool same_sources(Checker *c, const Function *f, const Function *decl) {
    if (!region_count(decl->result)) {
        return !child(f->node, R_FROM);
    }
    if (several_sources(c, f)) {
        return true;
    }
    if (f->arity != decl->arity) {
        return false;
    }
    for (size_t i = 0; i < f->arity; ++i) {
        if (f->params[i].source != decl->params[i].source) {
            return false;
        }
    }
    return true;
}
static void check_method(Checker *c, Function *f) {
    const Trait *trait = f->implementation->header.trait;
    const Token *token = token_of(f->node, R_NAME);
    const char *name = token_text(c->syntax, token);
    Function *decl = method_of(trait, name);
    if (!decl) {
        trait_error(
            c, trait, token->span,
            combine(c->arena, "`", name,
                    is_effect(trait) ? "` is no item of the effect" : "` is no item of the trait"));
        return;
    }
    signature(c->checked, decl);
    if (f->unread_signature || decl->unread_signature) {
        return;
    }
    const bool in_error =
        f->invalid_value || holds_unknown(decl) || !f->result.name || holds_unknown(f);
    // An operation that uses an effect is told of as one.
    if (is_effect(trait) && (child(f->node, R_EFFECTS) || child(decl->node, R_EFFECTS))) {
        f->misfit = true;
        return;
    }
    const bool unsafe_fn = tag_of(f->node, R_SAFETY) == V_UNSAFE;
    const char *message = NULL;
    if (unsafe_fn != (tag_of(decl->node, R_SAFETY) == V_UNSAFE)) {
        message = unsafe_fn ? "the trait declares this a `fn`, and the impl writes it `unsafe fn`"
                            : "the trait declares this an `unsafe fn`, and the impl writes it `fn`";
    } else if (f->waits != decl->waits) {
        message = f->waits ? "the trait declares this a `fn`, and the impl writes it `async fn`"
                           : "the trait declares this an `async fn`, and the impl writes it `fn`";
    } else {
        // A type that is wrong may be all that tells them apart.
        const bool matches =
            in_error ? same_form(f, decl) : implements_signature(c->arena, f, decl);
        if (!matches || (!in_error && !same_sources(c, f, decl))) {
            message = combine(
                c->arena, "`", name,
                is_effect(trait)
                    ? "` is not of the shape its effect declares, with the impl's arguments put in"
                    : "` is not of the shape its trait declares, with the impl's arguments put in");
        }
    }
    if (message) {
        diagnose(c->syntax, (Problem){.span = token->span,
                                      .text = message,
                                      .note_file = &decl->module->syntax->file,
                                      .note_span = token_of(decl->node, R_NAME)->span,
                                      .note = "declared here"});
        f->misfit = true;
    }
}
typedef enum { VALID_HEADER, INVALID_HEADER } HeaderState;
static void check_items(Checker *c, const Implementation *impl, HeaderState header) {
    const Trait *trait = impl->header.trait;
    const Item *item = trait->item;
    const Node *items = impl->node->kind == N_IMPL ? child(impl->node, R_ITEMS) : NULL;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if (n->kind != N_ASSOC_TYPE && n->kind != N_FN) {
            continue;
        }
        const Token *at = token_of(n, R_NAME);
        const char *name = token_text(item->module->syntax, at);
        if (refused_member(item->module->syntax, n)) {
            continue;
        }
        const Node *it = items;
        while (it) {
            if ((it->kind == N_ASSOC_TYPE || it->kind == N_FN) && !extern_function(it) &&
                equals(spelling(c->syntax, token_of(it, R_NAME)), name)) {
                break;
            }
            it = it->next;
        }
        if (!it && n->kind == N_FN && child(n, R_BODY)) {
            Function *method = method_of(trait, name);
            if (method && !impl->generics.count) {
                signature(c->checked, method);
                if (method->index == SIZE_MAX) {
                    enqueue(c->checked, method);
                }
                DefaultTaken *taken = NEW(c->arena, DefaultTaken, 1);
                *taken = (DefaultTaken){.impl = impl, .method = method};
                *c->checked->default_tail = taken;
                c->checked->default_tail = &taken->next;
            }
        } else if (!it) {
            diagnose(c->syntax,
                     (Problem){.span = span_of(impl->header.at),
                               .text = combine(c->arena, "the impl lacks `", name,
                                               is_effect(trait)
                                                   ? "`, which the effect declares"
                                                   : "`, which the trait declares with no default"),
                               .note_file = &item->module->syntax->file,
                               .note_span = at->span,
                               .note = "declared here"});
        }
    }
    for (Association *a = impl->associated; a; a = a->next) {
        const Node *decl = trait_item(trait, a->name);
        if (!decl || decl->kind != N_ASSOC_TYPE) {
            trait_error(c, trait, token_of(a->node, R_NAME)->span,
                        combine(c->arena, "`", a->name,
                                is_effect(trait) ? "` is no item of the effect"
                                                 : "` is no item of the trait"));
        }
        const Type type = impl_type(impl, a);
        if (header == VALID_HEADER && decl && decl->kind == N_ASSOC_TYPE) {
            check_association(c, impl, a, decl);
        }
        refuse_must_close(c, type, a->node);
    }
    for (Function *f = impl->methods; f; f = f->next_method) {
        check_method(c, f);
    }
}
void verify_traits(Checker *c) {
    for (Implementation *impl = c->checked->blocks; impl; impl = impl->next_block) {
        c->module = impl->module;
        c->syntax = impl->module->syntax;
        if (impl->node->kind == N_IMPL) {
            read_impl_effects(c, impl);
            check_default(c, impl);
        }
        if (is_brought(impl->module->scope->package)) {
            continue;
        }
        const size_t before = c->syntax->error_count;
        check_header(c, impl);
        const HeaderState state = before == c->syntax->error_count ? VALID_HEADER : INVALID_HEADER;
        if (impl->header.trait->lang == LI_COPY) {
            check_copy(c, impl);
        }
        check_items(c, impl, state);
        if (impl->header.trait->lang == LI_DESTROY) {
            check_destroy(c, impl);
        }
    }
}
