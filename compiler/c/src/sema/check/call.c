#include "comptime.h"
#include "effects.h"
#include "inference.h"
#include "reflection.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/traits.h"
#include "sema/types/callable.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef enum { FIXED_ARITY, VARARGS } Arity;
static bool argument_count(Checker *c, const Node *n, size_t arity, Arity mode) {
    const size_t actual = node_count(child(n, R_ARGS));
    if (actual == arity || (mode == VARARGS && actual > arity)) {
        return true;
    }
    Buffer msg = {.arena = c->arena};
    write_string(&msg, mode == VARARGS ? "expected at least " : "expected ");
    decimal(&msg, arity);
    write_string(&msg, arity == 1 ? " argument, found " : " arguments, found ");
    decimal(&msg, actual);
    repeat(&msg, 0, 1);
    check_error(c, n, msg.data);
    return false;
}
bool arguments(Checker *c, const Node *n, size_t arity) {
    return argument_count(c, n, arity, FIXED_ARITY);
}
Expr *check_argument(Checker *c, const Node *n, Type type, Expect expect) {
    if (n->kind == N_COMPTIME) {
        check_error(c, n,
                    "a `comptime` block in parentheses holds the fields of a struct's or a "
                    "variant's value, and what a function takes has no names: a value picked by "
                    "one is put in parentheses of its own");
        abandon_inference(type);
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (n->kind == N_LABELED) {
        check_error(c, n, "a call does not name its arguments");
        n = required(n, R_VALUE);
        type = unknown_type();
        expect = INVALID_HINT;
    }
    Expr *e = check_as(c, n, type, expect);
    if (expect == INVALID_HINT) {
        // Even a parameter of unknown_type() type takes its argument by value.
        e = given(c, e, type, GIVEN);
    }
    if (e->kind == BORROW && e->type.kind == MUT_REF && e->node == e->first->node) {
        e->value.reserved = true;
    }
    return e;
}
Expr *failed_call(Checker *c, const Node *n) {
    // What it gives away is given all the same, as a closure's capture.
    Expr *failed = make_expr(c, n, BLOCK, unknown_type(), NULL);
    Expr **tail = &failed->first;
    for (const Node *arg = child(n, R_ARGS); arg; arg = arg->next) {
        // A word of a loop, as `f` of `value.get(f)`, may be right, were what takes it known.
        if (arg->kind != N_COMPTIME && arg->kind != N_FIELD_VALUE && !turn_named(c, arg)) {
            const Node *value = arg->kind == N_LABELED ? required(arg, R_VALUE) : arg;
            *tail = check_as(c, value, unknown_type(), INVALID_HINT);
            tail = &(*tail)->next;
        }
    }
    return failed;
}
// Whether generic arguments are written after the name that the call `n` is by, which takes none.
static bool refuse_arguments(Checker *c, const Node *n) {
    if (!has_types(required(n, R_CALLEE))) {
        return false;
    }
    check_error(c, required(n, R_CALLEE), "this takes no generic arguments");
    return true;
}
// The call `n` that gives nothing, beside whose arguments stands `taken`, which it names: a closure
// captures that.
static Expr *failed_beside(Checker *c, const Node *n, Expr *taken) {
    Expr *failed = failed_call(c, n);
    taken->next = failed->first;
    failed->first = taken;
    return failed;
}
static Expr *no_method(Checker *c, const Node *n, Type type, const Token *at) {
    const Member *field = member_of(type, token_text(c->syntax, at));
    if (field && required(n, R_CALLEE)->kind == N_GENERIC) {
        check_error(c, required(n, R_CALLEE), TYPES_OF_VALUE);
        return failed_call(c, n);
    }
    if (field && has_types(required(n, R_CALLEE))) {
        const char *head = combine(c->arena, "`", field->name,
                                   "` is a field, and what it holds is called as `(value.");
        diagnose(c->syntax, (Problem){.span = at->span,
                                      .text = combine(c->arena, head, field->name, "[..])()`")});
        return failed_call(c, n);
    }
    if (field && (field->type.kind == FUNCTION_TYPE ||
                  (reference(field->type) && element_of(field->type)->kind == FUNCTION_TYPE))) {
        const char *head =
            combine(c->arena, "`", field->name, "` is a field, which is called as `(value.");
        diagnose(c->syntax,
                 (Problem){.span = at->span, .text = combine(c->arena, head, field->name, ")()`")});
        return failed_call(c, n);
    }
    if (type.kind != UNKNOWN && !(type.kind == TYPE_PARAM && type_parameter(type)->invalid_bound)) {
        const Record *record = record_if_any(type);
        const char *owner = record && record->item && !is_closure(type)
                                ? combine(c->arena, "`", record->item->name, "`")
                                : type_phrase(c->arena, type);
        const char *start = combine(c->arena, owner, " has no method `", "");
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(c->arena, start, token_text(c->syntax, at), "`")});
    }
    return failed_call(c, n);
}
typedef struct {
    Expr *receiver;
    Type owner;
    Type want;
    // `Conv[i32]` of `Conv[i32].conv(x)`, whose function is called by the name of its trait.
    const Node *trait;
} CallSite;
// Of a call of a trait's function on a parameter or a `dyn`, the arguments that its bound states,
// where one alone is by that trait: of several the call's own say which is meant.
static void bound_arguments(const Trait *trait, Generics g) {
    const Type self = g.args[0].type;
    const Bound *stated = NULL;
    for (const Bound *b = self.kind == TYPE_PARAM ? type_parameter(self)->bounds
                                                  : bound_if_any(self);
         b; b = b->next) {
        if (b->trait == trait) {
            if (stated) {
                return;
            }
            stated = b;
        }
    }
    for (size_t i = 1; stated && i < g.count && i < trait->generics.count; ++i) {
        g.args[i] = stated->args.args[i];
    }
}
// Of `f`, called by the name of its type as `id` writes it, the arguments that the name states.
// `owner` becomes the type itself; false where the name is wrong.
static bool owner_arguments(Checker *c, const Node *n, const Node *id, const Function *f,
                            Generics g, Type *owner) {
    const Node *base = required(id, R_BASE);
    const char *name = record_if_any(f->owner) ? named_record(f->owner)->item->name
                                               : token_text(c->syntax, base->first);
    if (has_types(base) && record_if_any(f->owner)) {
        *owner = infer_instance(c, base, named_record(f->owner)->item->value.record);
        if (owner->kind == UNKNOWN) {
            (void)failed_call(c, n);
            return false;
        }
    } else if (has_types(base) && owner->kind != ARRAY_TYPE &&
               !read_arguments(c, base, name, g, 0, f->impl_count)) {
        return false;
    }
    if (base->kind == N_NAME && equals(spelling(c->syntax, base->first), "Self")) {
        infer(g, f->owner, c->function->owner);
    } else if ((owner->kind == ARRAY_TYPE && element_if_any(*owner)) ||
               (record_if_any(*owner) && named_record(*owner)->item &&
                record_if_any(*owner) != named_record(*owner)->item->value.record)) {
        infer(g, f->owner, *owner);
    }
    return true;
}
static Expr *boxed_argument(Checker *c, const Node *n, Type expected, Type box) {
    Checker boxed = *c;
    boxed.boxed_arg = n;
    boxed.boxed_fn = box;
    Expr *given = check_argument(&boxed, n, expected, GIVEN);
    c->history = boxed.history;
    return given;
}
// Of an argument past `...`, that C takes a value of its type so.
static void check_variadic(Checker *c, const Expr *arg) {
    const Type extra = arg->type;
    if (extra.kind != UNKNOWN && !unbound_number(extra) &&
        !(integer(extra) && (extra.bits == 32 || extra.bits == 64)) &&
        !(extra.kind == FLOAT && extra.bits == 64) && !c_pointer(extra)) {
        check_error(c, arg->node,
                    combine(c->arena,
                            "an argument past `...` is an `i32`, `u32`, `i64`, `u64`, "
                            "`isize`, `usize`, `f64`, a raw pointer, an `extern fn` or an "
                            "`Option` of one, not `",
                            extra.name, "`"));
    }
}
// Of the arguments `g` of `f` those that a call states or leaves open. The type of an effect's
// implementation is that of the `with` that gives it, which is held to it there.
static Generics stated_by_call(const Function *f, Generics g) {
    const bool given = is_effect(f->trait) && inferred(g);
    g.count = given ? 0 : g.count - f->effects.direct;
    return g;
}
// Leaves untold what the values passed from `arg` on leave open: something wrong beside may be why.
static void abandon_passed(const Expr *arg) {
    for (; arg; arg = arg->next) {
        const Expr *value = arg->kind == IMPLEMENTATION ? arg->first : arg;
        if (value->kind != BINDING || !value->value.binding->effect) {
            abandon_inference(arg->type);
        }
    }
}
// Holds a call of `f` with something wrong beside to the bounds of what is known of its arguments.
static void hold_known(Checker *c, const Node *n, const Function *f, Generics g) {
    g = substitute_arguments(c->arena, (Generics){0}, g);
    if (open_arguments(g) || !inferred(g)) {
        (void)known_bounds_hold(c, n, stated_by_call(f, g), ALL_BOUNDS);
    } else {
        (void)check_bounds(c, n, f, g);
    }
}
// The instance that the call `e` is of, once its arguments are read.
static void settle_callee(Checker *c, Expr *e, Generics g, const Node *inference_site,
                          bool valid_arguments) {
    Function *f = e->value.callee;
    if ((inferred(g) || valid_arguments) && infer_missing(c, inference_site, g)) {
        infer_stated(c, e->node, g, true);
        if (open_arguments(g)) {
            g = substitute_arguments(c->arena, (Generics){0}, g);
        }
        if (!open_arguments(g)) {
            (void)check_bounds(c, e->node, f, g);
        } else if (!known_bounds_hold(c, e->node, stated_by_call(f, g), ALL_BOUNDS)) {
            abandon_arguments(stated_by_call(f, g));
        }
        note_callee(c->checked, c->arena, f);
        e->value.callee = function_instance(c->arena, f, g);
        e->type = e->value.callee->result;
        if (f->trait) {
            (void)resolve_method(c->arena, e->value.callee);
        }
    } else {
        hold_known(c, e->node, f, g);
        abandon_passed(e->first);
    }
}
// Whether the type that the call names `f` after, at `id`, is one that `f` is declared for.
static bool fits_owner(Checker *c, const Node *id, const Function *f, CallSite site, Generics g) {
    const Type owner = site.owner;
    return id->kind != N_FIELD || f->trait || !record_if_any(f->owner) || !record_if_any(owner) ||
           !named_record(owner)->item ||
           (!site.receiver && record_if_any(owner) == named_record(owner)->item->value.record &&
            !has_types(required(id, R_BASE)) && !equals(spelling(c->syntax, id->first), "Self")) ||
           accepts_owner(c, token_of(id, R_NAME), f, owner, g);
}
// Reads the arguments that `callee` writes for the parameters of `f` into `g`. Gives false where
// one is wrong.
static bool read_written(Checker *c, const Node *callee, const Function *f, Generics g) {
    return !has_types(callee) || read_arguments(c, callee, f->name, g, f->impl_count,
                                                g.count - f->impl_count - f->effects.direct);
}
static Expr *invoke(Checker *c, const Node *n, Function *f, CallSite site) {
    signature(c->checked, f);
    if (f->trait && f->trait->lang == LI_DESTROY) {
        check_error(c, n,
                    "a destructor is not called by its name: it runs where the value ends, as at "
                    "`.drop()`");
    }
    if (f->intrinsic == NOT_IMPLEMENTED) {
        warn_unimplemented(c->module, n);
    }
    Expr *receiver = site.receiver;
    const Type want = site.want;
    if (tag_of(f->node, R_SAFETY) == V_UNSAFE && !c->in_unsafe && !f->unread_signature) {
        check_error(c, n, "an `unsafe fn` is called in an `unsafe` block");
    }
    const size_t start = receiver ? 1 : 0;
    const Arity mode = variadic_function(f) ? VARARGS : FIXED_ARITY;
    const size_t written = f->arity - f->effects.passed;
    const Node *callee = required(n, R_CALLEE);
    const Node *id = has_types(callee) ? required(callee, R_BASE) : callee;
    Generics g = fresh_arguments(c->arena, f->generics);
    if (receiver && (written < start || !has_receiver(f))) {
        c->function->invalid = true;
        return failed_call(c, n);
    }
    if (!f->result.name || f->unread_signature) {
        read_written(c, callee, f, g);
        return failed_call(c, n);
    }
    const bool unknown = holds_unknown(f);
    if (is_misread(f)) {
        (c->function->enclosing ? c->function->enclosing : c->function)->calls_misread = true;
    }
    if (site.owner.kind != UNKNOWN &&
        (receiver ? f->params[0].type.kind == UNKNOWN : f->trait || f->owner.kind == TYPE_PARAM)) {
        infer(g, f->owner, site.owner);
    }
    if (id->kind == N_FIELD && !receiver && f->owner.name && !f->trait &&
        !owner_arguments(c, n, id, f, g, &site.owner)) {
        return failed_call(c, n);
    }
    if (site.trait) {
        assert(f->trait);
        if (!read_arguments(c, site.trait, f->trait->item->name, g, 1, f->impl_count - 1)) {
            return failed_call(c, n);
        }
    }
    if (!read_written(c, callee, f, g)) {
        return failed_call(c, n);
    }
    const bool arity_matches = argument_count(c, n, written - start, mode);
    if (receiver) {
        infer(g, f->params[0].type, receiver->type);
        infer_stated(c, n, g, false);
    }
    if (!fits_owner(c, id, f, site, g)) {
        return failed_call(c, n);
    }
    if (f->trait) {
        bound_arguments(f->trait, g);
    }
    const Generics stated = stated_by_call(f, g);
    const bool misplaced = c->invalid_hint && want.kind == UNKNOWN;
    const Type box = boxed_type(n == c->returned_call ? success_type(want) : want);
    const Type held = boxed_type(f->result);
    const bool bare_array =
        !receiver && site.owner.kind == ARRAY_TYPE && !element_if_any(site.owner);
    if (bare_array && arity_matches) {
        Generics owner = g;
        owner.count = f->impl_count;
        (void)infer_missing(c, required(id, R_BASE), owner);
    }
    const Node *inference_site = f->owner.name || f->trait ? n : callee;
    const bool abandoned = !inferred(g) && c->invalid_hint;
    if (!inferred(g)) {
        if (!receiver && f->impl_count && !f->trait && id->kind == N_FIELD) {
            Generics owner = g;
            owner.count = f->impl_count;
            (void)infer_missing(c, required(id, R_BASE), owner);
        }
        (void)infer_missing(c, inference_site, stated);
    }
    bool valid_arguments = true;
    Expr *e = make_expr(c, n, CALL, unknown_type(), receiver);
    // Even where no instance can be made, the declaration says whether the call waits.
    e->value.callee = f;
    Expr **tail = receiver ? &receiver->next : &e->first;
    size_t index = start;
    const Called called = {.args = g, .result = f->result, .want = want, .wrong_place = abandoned};
    const Called *around = c->called;
    c->called = &called;
    for (const Node *a = child(n, R_ARGS); a; a = a->next) {
        if (index < written) {
            const Type pattern = f->params[index++].type;
            Type expected = substitute(c->arena, g, pattern);
            const bool open = abandoned && pattern.kind == TYPE_PARAM &&
                              resolve_type(c->arena, expected).kind == INFER_TYPE;
            if (open) {
                expected = unknown_type();
            }
            const bool of_place = pattern.kind == TYPE_PARAM && want.kind != UNKNOWN &&
                                  holds_error(want, 0) &&
                                  resolve_type(c->arena, expected).kind == UNKNOWN;
            if (!unknown && (open || of_place)) {
                c->unstated_arg = a;
            }
            if (pattern.kind == UNKNOWN ||
                (unknown && depends_on_arguments(pattern) && expected.open) ||
                (expected.kind == INFER_TYPE && resolve_type(c->arena, expected).kind == UNKNOWN)) {
                *tail = check_argument(c, a, unknown_type(), INVALID_HINT);
            } else if (box.kind == FUNCTION_TYPE &&
                       (expected.kind == UNKNOWN || expected.kind == INFER_TYPE) &&
                       same_type(pattern, held)) {
                *tail = boxed_argument(c, a, expected, box);
            } else {
                *tail = check_argument(c, a, expected, GIVEN);
            }
            if ((*tail)->type.kind == UNKNOWN) {
                if (pattern.kind != UNKNOWN && depends_on_arguments(pattern)) {
                    // What it would have stated is asked of no other argument.
                    abandon_inference(expected);
                    valid_arguments = false;
                }
            } else {
                infer(g, pattern, (*tail)->type);
                infer_stated(c, n, g, false);
                if (((*tail)->type.open || abandoned) && inferred(g)) {
                    (void)equate(c->arena, substitute(c->arena, g, pattern), (*tail)->type);
                }
            }
        } else if (mode == FIXED_ARITY) {
            *tail = check_argument(c, a, unknown_type(), INVALID_HINT);
        } else {
            *tail = check_argument(c, a, unknown_type(), GIVEN);
            check_variadic(c, *tail);
        }
        tail = &(*tail)->next;
    }
    c->called = around;
    if (receiver && receiver->type.kind == UNKNOWN) {
        abandon_inference(substitute(c->arena, g, f->params[0].type));
    }
    if (misplaced && !abandoned) {
        // What is wrong with its place may be why nothing states one.
        abandon_inference(substitute(c->arena, g, f->result));
    }
    if (f->invalid_signature) {
        // What is wrong with it may be why nothing states one.
        (void)infer_missing(c, inference_site, stated);
        abandon_arguments(stated);
    }
    if (!arity_matches) {
        (void)pass_effects(c, n, f, g, tail);
        hold_known(c, n, f, g);
        abandon_arguments(stated);
        // How many it takes may be why nothing states what they leave open.
        abandon_passed(e->first);
        e->type = substitute(c->arena, g, f->result);
        return e;
    }
    if (!pass_effects(c, n, f, g, tail)) {
        // An effect that is not in force may be why nothing states one.
        abandon_arguments(stated);
        hold_known(c, n, f, g);
        e->type = substitute(c->arena, g, f->result);
        return e;
    }
    if (bare_array && !valid_arguments) {
        if (!depends_on_arguments(f->result)) {
            e->type = f->result;
        }
        return e;
    }
    if (abandoned) {
        // Beside a wrong type stated for what it gives, nothing that is still open is told of.
        hold_known(c, n, f, g);
        abandon_arguments(stated);
        e->type = substitute(c->arena, g, f->result);
        return e;
    }
    settle_callee(c, e, g, inference_site, valid_arguments);
    return e;
}
// What is written of the value a method is called on. One that is moved out is named by its place
// alone, and what is lent is the value, `x.move()`.
static const Node *receiver_node(const Node *call, const Expr *receiver) {
    if (receiver->kind != TAKE || call->kind != N_CALL) {
        return receiver->node;
    }
    const Node *callee = required(call, R_CALLEE);
    if (has_types(callee)) {
        callee = required(callee, R_BASE);
    }
    const Node *of = callee->kind == N_FIELD ? required(callee, R_BASE) : receiver->node;
    while (of->kind == N_PAREN) {
        of = required(of, R_INNER);
    }
    return of;
}
// A specialized impl infers its parameters from its header. Its receiver
// is lent again until those variables have settled.
static bool inferred_receiver(const Function *f) {
    if (!f->impl_count || !record_if_any(f->owner)) {
        return false;
    }
    Generics g = named_record(f->owner)->generics;
    for (size_t i = 0; i < g.count; ++i) {
        const Argument arg = g.args[i];
        const Parameter *p = arg.type.kind == TYPE_PARAM ? parameter_if_any(arg.type) : arg.symbol;
        if (!p || p->index != i) {
            return true;
        }
    }
    return false;
}
// As `fits_owner`, of the call at `n` on the value `base`.
static bool called_on_owner(Checker *c, const Node *n, const Function *f, const Expr *base,
                            CallSite site) {
    site.owner = without_reference(base->type);
    const Node *callee = required(n, R_CALLEE);
    const Generics g = fresh_arguments(c->arena, f->generics);
    infer(g, f->owner, site.owner);
    return fits_owner(c, has_types(callee) ? required(callee, R_BASE) : callee, f, site, g);
}
static Expr *call_method(Checker *c, const Node *n, Function *f, const Token *at, CallSite site) {
    Expr *base = site.receiver;
    signature(c->checked, f);
    const bool held = !is_effect(f->trait) || hold_operation(c, n, f);
    if (!f->trait || is_effect(f->trait)) {
        if (!check_visibility(c->module, at, f->module, f->node, token_of(f->node, R_NAME))) {
            return failed_call(c, n);
        }
        check_available(c->module, at, f->module, f->node);
    } else {
        const Token *named = token_of(f->node, R_NAME);
        note_use(c->module, at, f->module, named, token_text(f->module->syntax, named));
    }
    if (!f->result.name || f->unread_signature) {
        if (base) {
            (void)called_on_owner(c, n, f, base, site);
            read_written(c, required(n, R_CALLEE), f, fresh_arguments(c->arena, f->generics));
        }
        return failed_call(c, n);
    }
    if (base) {
        if (!has_receiver(f) && !held) {
            return failed_call(c, n);
        }
        if (!has_receiver(f)) {
            const Node *written = required(n, R_CALLEE);
            const Generics g = fresh_arguments(c->arena, f->generics);
            if (!called_on_owner(c, n, f, base, site) || !read_written(c, written, f, g)) {
                return failed_call(c, n);
            }
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = combine(
                                   c->arena, "`", token_text(c->syntax, at),
                                   "` takes no `self`: it is called on the type, and on no value"),
                               .note_file = &f->module->syntax->file,
                               .note_span = token_of(f->node, R_NAME)->span,
                               .note = "declared here"});
            abandon_inference(base->type);
            return failed_call(c, n);
        }
        const Type self = f->params[0].type;
        Type owner = without_reference(base->type);
        site.owner = owner;
        if (owner.kind == DYN_TYPE && !reference(self)) {
            dyn_value(c, base->node, owner);
            base->type = owner;
            c->function->invalid = true;
        } else if (self.kind != SHARED_REF || base->type.kind != SHARED_REF ||
                   reference(*element_of(base->type)) || inferred_receiver(f)) {
            base = auto_deref(c, base);
            if (reference(self)) {
                base = borrow(c, receiver_node(n, base), base, self.kind);
                base->value.reserved = self.kind == MUT_REF;
            } else {
                base = given(c, base, self, RETURNED);
            }
        }
    }
    site.receiver = base;
    return invoke(c, n, f, site);
}
static Expr *type_method(Checker *c, const Node *n, Type owner, const Token *at, Type want) {
    Function *f = bound_method(c, owner, at);
    if (f) {
        return call_method(c, n, f, at, (CallSite){.owner = owner, .want = want});
    }
    f = method_named(c->checked, owner, token_text(c->syntax, at));
    if (!f && (numeric(owner) || owner.kind == CHARACTER)) {
        const Builtin op = builtin_method(spelling(c->syntax, at));
        if (op == EXACT || op == FITS || (op == WRAPPING && owner.kind != CHARACTER)) {
            if (refuse_arguments(c, n)) {
                return failed_call(c, n);
            }
            const Node *callee = required(n, R_CALLEE);
            return number_conversion(c, n, required(callee, R_BASE), owner, op);
        }
    }
    if (!f || !visible_from(c->module, f->module, f->node)) {
        const Node *callee = required(n, R_CALLEE);
        const Node *id = has_types(callee) ? required(callee, R_BASE) : callee;
        const size_t before = c->syntax->error_count;
        Function *method = trait_method_of_type(c, &owner, required(id, R_BASE), at);
        if (method) {
            f = method;
        } else if (owner.open) {
            abandon_inference(owner);
            if (before != c->syntax->error_count) {
                return failed_call(c, n);
            }
        }
    }
    return f ? call_method(c, n, f, at, (CallSite){.owner = owner, .want = want})
             : no_method(c, n, owner, at);
}
static Expr *record_method(Checker *c, const Node *n, const Node *base, const Item *item,
                           const Token *at, Type want) {
    Type owner = declared_type(c, item);
    if (owner.kind == ENUM_TYPE && variant_named(record_of(owner), token_text(c->syntax, at)) &&
        refuse_arguments(c, n)) {
        return failed_call(c, n);
    }
    if (owner.kind != UNKNOWN && !associated_item(c->checked, owner, token_text(c->syntax, at))) {
        owner = infer_instance(c, base, item->value.record);
    }
    return owner.kind == UNKNOWN ? failed_call(c, n) : type_method(c, n, owner, at, want);
}
static Type receiver_type(Type type) {
    while (reference(type)) {
        assert(element_if_any(type));
        type = *element_of(type);
    }
    return type;
}
static Expr *method_call(Checker *c, const Node *n, const Node *callee, Type want) {
    const Node *base = required(callee, R_BASE);
    const Token *at = token_of(callee, R_NAME);
    const Text name = spelling(c->syntax, at);
    const bool drop = equals(name, "drop");
    if (drop || equals(name, "move")) {
        if (base->kind == N_NAME) {
            const char *id = token_text(c->syntax, base->first);
            const Item *module = item_named(c->module, id);
            if (module && module->node && module->node->kind == N_FILE && !local_binding(c, id)) {
                return NULL;
            }
        }
        if (refuse_arguments(c, n)) {
            return failed_call(c, n);
        }
        Expr *value = check_as(c, base, unknown_type(), PLACE);
        (void)arguments(c, n, 0);
        if (value->type.kind == UNKNOWN) {
            return drop ? make_expr(c, n, DROP, unit_type(), value)
                        : make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
        const Binding *held = base_binding(value);
        if (drop && must_close(value->type)) {
            check_error(
                c, n,
                combine(
                    c->arena, "`", value->type.name,
                    "` is must-close: it ends by being closed, and `.drop()` does not close it"));
            value->type = unknown_type();
        } else if (array_place(value)) {
            check_error(c, value->node, "a value of an array is not ended by itself: the array is");
            value->type = unknown_type();
        } else if (behind_reference(value)) {
            check_error(
                c, value->node,
                behind_pointer(value)
                    ? "`.move()` and `.drop()` end a place, and this one is behind a pointer"
                    : "`.move()` and `.drop()` end a place, and this one is behind a reference");
            value->type = unknown_type();
        } else if (cannot_take(c, value) ||
                   (held && held->function != c->function && cannot_give(c, value->node, held))) {
            value->type = unknown_type();
        } else if (is_place(value)) {
            value = make_expr(c, value->node, TAKE, value->type, value);
        } else if (!drop) {
            check_error(c, base, "this value is in no place, and is given away without `.move()`");
            return make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
        return drop ? make_expr(c, n, DROP, unit_type(), value) : value;
    }
    const Node *root = has_types(base) ? required(base, R_BASE) : base;
    const Item *head = path_item(c->module, root);
    if (((head && head->node->kind == N_FN) ||
         (base->kind == N_NAME && equals(spelling(c->syntax, base->first), "Never"))) &&
        !local_binding(c, token_text(c->syntax, root->first)) && !turn_named(c, root) &&
        !parameter_named(c->generics, token_text(c->syntax, root->first))) {
        const char *path = copy_text(c->arena, span_text(c->syntax, span_of(base)));
        check_error(
            c, base,
            combine(c->arena, "`", path,
                    "` has nothing that is named after it, as a module, a struct, an enum, a "
                    "trait or an effect has"));
        return failed_call(c, n);
    }
    const bool states = has_types(required(n, R_CALLEE));
    Expr *reflected = states ? NULL : reflected_call(c, n, callee);
    if (reflected) {
        return reflected;
    }
    if (c->turn && turn_named(c, base)) {
        const Type owner = reflected_type(c, base);
        if (owner.kind != UNKNOWN) {
            return type_method(c, n, owner, at, want);
        }
    }
    const Builtin op = builtin_method(name);
    if (head && head->node->kind == N_EFFECT &&
        !local_binding(c, token_text(c->syntax, root->first))) {
        if (root != base) {
            check_error(c, n, "this takes no generic arguments");
            return failed_call(c, n);
        }
        check_available(c->module, root->last, head->module, head->node);
        Trait *trait = head->value.trait;
        const char *member = token_text(c->syntax, at);
        Function *function = named_method(trait->functions, member);
        if (function) {
            return call_method(c, n, function, at, (CallSite){.want = want});
        }
        Function *operation_fn = method_of(trait, member);
        if (!operation_fn) {
            return no_method(c, n, (Type){.name = head->name, .kind = UNIT}, at);
        }
        signature(c->checked, operation_fn);
        note_use(c->module, at, operation_fn->module, token_of(operation_fn->node, R_NAME),
                 token_text(c->syntax, at));
        check_visibility(c->module, at, operation_fn->module, operation_fn->node,
                         token_of(operation_fn->node, R_NAME));
        Expr *object = effect_receiver(c, n, operation_fn);
        if (!object) {
            c->function->invalid = true;
            if (operation_fn->unread_signature || !has_receiver(operation_fn)) {
                return failed_call(c, n);
            }
            // What it gives is known without the implementation.
            object = make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
        return invoke(c, n, operation_fn, (CallSite){.receiver = object, .want = want});
    }
    if (head && head->node->kind == N_TRAIT &&
        !local_binding(c, token_text(c->syntax, root->first))) {
        if (!lookup_item(c->module, root)) {
            return failed_call(c, n);
        }
        Function *f = method_of(head->value.trait, token_text(c->syntax, at));
        if (f) {
            return call_method(c, n, f, at, (CallSite){.want = want, .trait = base});
        }
        const char *start = combine(c->arena, "`", head->name, "` has no method `");
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(c->arena, start, token_text(c->syntax, at), "`")});
        return failed_call(c, n);
    }
    if (root->kind == N_NAME && equals(spelling(c->syntax, root->first), "Array")) {
        Type array = {.kind = ARRAY_TYPE, .name = "Array"};
        if (has_types(base) || !associated_item(c->checked, array, token_text(c->syntax, at))) {
            array = read_array(c, base);
            if (array.kind == UNKNOWN) {
                return failed_call(c, n);
            }
        }
        return type_method(c, n, array, at, want);
    }
    if (has_types(base) && required(base, R_BASE)->kind == N_NAME) {
        const char *id = token_text(c->syntax, base->first);
        const Item *item = item_named(c->module, id);
        if (primitive(id).kind != UNKNOWN && !local_binding(c, id)) {
            check_error(c, base, "this takes no generic arguments");
            return failed_call(c, n);
        }
        if (item && item->node && (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) &&
            !local_binding(c, id)) {
            return record_method(c, n, base, item, at, want);
        }
        if (type_name(item) && !local_binding(c, id)) {
            // It takes no arguments, which is told.
            (void)named_type(c, item, base);
            return failed_call(c, n);
        }
    }
    if (base->kind == N_NAME) {
        const char *id = token_text(c->syntax, base->first);
        const Item *u = item_named(c->module, id);
        if (u && u->node && u->node->kind == N_FILE && !local_binding(c, id)) {
            return NULL;
        }
        if (!local_binding(c, id) && !strcmp(id, "Self")) {
            if (!c->function->owner.name) {
                (void)type_expression(c, base);
                return failed_call(c, n);
            }
            if (!record_if_any(c->function->owner) && !c->function->trait &&
                !c->function->implementation) {
                self_is_no_struct(c, base, c->function->owner);
                return failed_call(c, n);
            }
            return type_method(c, n, c->function->owner, at, want);
        }
        const Parameter *p = parameter_named(c->generics, id);
        if (p && !local_binding(c, id) && p->node->kind == N_TYPE_PARAM) {
            return type_method(c, n, c->generics.args[p->index].type, at, want);
        }
        if (u && u->node && !local_binding(c, id)) {
            if (u->node->kind == N_STRUCT || u->node->kind == N_ENUM) {
                return record_method(c, n, base, u, at, want);
            }
        }
        if (type_name(u) && !local_binding(c, id)) {
            const Type owner = named_owner(c, u, base);
            return owner.kind == UNKNOWN ? failed_call(c, n) : type_method(c, n, owner, at, want);
        }
        const Type to = primitive(id);
        if (to.kind != UNKNOWN && !local_binding(c, id)) {
            return type_method(c, n, to, at, want);
        }
    } else if (root->kind == N_FIELD && required(root, R_BASE)->kind == N_NAME) {
        const char *id = token_text(c->syntax, root->first);
        const Item *module = item_named(c->module, id);
        if (module && module->node && module->node->kind == N_FILE && !local_binding(c, id)) {
            const Item *item = lookup_item(c->module, root);
            if (type_name(item)) {
                const Type owner = named_owner(c, item, base);
                return owner.kind == UNKNOWN ? failed_call(c, n)
                                             : type_method(c, n, owner, at, want);
            }
            if (item && item->node &&
                (item->node->kind == N_STRUCT || item->node->kind == N_ENUM)) {
                return record_method(c, n, base, item, at, want);
            }
            if (!item) {
                return failed_call(c, n);
            }
        }
    }
    Expr *value = check_as(c, base, unknown_type(), PLACE);
    Type type = receiver_type(value->type);
    if (type.kind == INFER_TYPE) {
        type_needed(c, type, base);
        return failed_call(c, n);
    }
    // A type nests `TYPE_DEPTH_LIMIT` deep at most, so its boxes end.
    for (;;) {
        const size_t before = c->syntax->error_count;
        Function *fn = number_method(op, type)
                           ? method_named(c->checked, type, token_text(c->syntax, at))
                           : receiver_method(c, type, at);
        if (before != c->syntax->error_count) {
            return failed_call(c, n);
        }
        if (fn) {
            return call_method(c, n, fn, at, (CallSite){.receiver = value, .want = want});
        }
        if (!is_lang(type, LI_BOX)) {
            break;
        }
        Expr *got = box_get(c, base, auto_deref(c, value));
        if (!got) {
            break;
        }
        value = got;
        type = receiver_type(value->type);
    }
    if (type.kind != UNKNOWN && !states && equals(name, "field") &&
        node_count(child(n, R_ARGS)) == 1) {
        return field_by_name(c, n, value);
    }
    if (possible_method(c, type, at)) {
        type_needed(c, type, base);
        return failed_call(c, n);
    }
    value = auto_deref(c, value);
    if (!number_method(op, type)) {
        Expr *failed = no_method(c, n, type, at);
        value->next = failed->first;
        failed->first = value;
        return failed;
    }
    if (refuse_arguments(c, n)) {
        return failed_call(c, n);
    }
    if (!arguments(c, n, method_arity(op))) {
        return failed_call(c, n);
    }
    if (op >= COUNT_ONES && op <= TRAILING_ZEROS) {
        if (unbound_number(type)) {
            // Nothing states the number's type here, which its statement's end tells.
            return failed_call(c, n);
        }
        if (type.kind == SIGNED) {
            type = primitive(combine(c->arena, "u", type.name + 1, ""));
            value = builtin_expr(c, n, WRAPPING, type, value);
        }
        Expr *result = builtin_expr(c, n, op, type, value);
        return type.bits == 32 ? result : builtin_expr(c, n, WRAPPING, primitive("u32"), result);
    }
    Expr *tail = value;
    for (const Node *arg = child(n, R_ARGS); arg; arg = arg->next) {
        tail->next = check_argument(c, arg, type, GIVEN);
        tail = tail->next;
    }
    return builtin_expr(c, n, op, type, value);
}
static Expr *call_value(Checker *c, const Node *n, const Node *callee) {
    Expr *fn = check_as(c, callee, unknown_type(), PLACE);
    fn = closure_receiver(c, callee, fn);
    Type type = fn->type;
    while (reference(type) && reference(*element_of(type))) {
        fn = deref(c, callee, fn);
        type = fn->type;
    }
    if (is_lang(without_reference(type), LI_BOX)) {
        fn = through_boxes(c, fn);
        if (fn->kind == DEREF && fn->type.kind == FUNCTION_TYPE) {
            fn = fn->first;
        }
        type = fn->type;
    }
    Type target = without_reference(type);
    if (!known_for(c, target, LI_NONE, callee)) {
        return failed_call(c, n);
    }
    if (!has_signature(target)) {
        if (type.kind != UNKNOWN) {
            check_error(c, required(n, R_CALLEE), "expected a function");
        }
        return failed_beside(c, n, fn);
    }
    // A type that is wrong in part is wrong, as one that is written is.
    if (holds_error(target, 0)) {
        return failed_beside(c, n, fn);
    }
    Function *f = signature_of(target);
    if (target.kind == EXTERN_FUNCTION) {
        if (!c->in_unsafe) {
            check_error(c, n,
                        "an `extern fn` is called in an `unsafe` block, as C may have given it");
        }
        if (reference(type)) {
            fn = deref(c, callee, fn);
            type = fn->type;
        }
    }
    if (!arguments(c, n, f->arity - f->effects.passed)) {
        return failed_call(c, n);
    }
    if (type.kind == SHARED_REF && f->waits) {
        const Node *written = required(n, R_CALLEE);
        Expr *place = deref(c, written, fn);
        changeable(c, place, RUN_CLOSURE);
        fn = make_expr(c, written, BORROW, reference_to(c->arena, MUT_REF, target), place);
        fn->value.reserved = true;
    } else if (type.kind == MUT_REF && fn->kind != ERASE && fn->kind != TAKE) {
        fn = borrow(c, callee, deref(c, callee, fn), MUT_REF);
        fn->value.reserved = true;
    } else if (type.kind == FUNCTION_TYPE && is_place(fn)) {
        fn = make_expr(c, callee, TAKE, type, fn);
    }
    Expr *e = make_expr(c, n, CALL_FN, f->result, fn);
    e->value.callee = f;
    Expr **tail = &fn->next;
    size_t index = 0;
    for (const Node *a = child(n, R_ARGS); a; a = a->next) {
        *tail = check_argument(c, a, f->params[index++].type, GIVEN);
        tail = &(*tail)->next;
    }
    if (target.kind == FUNCTION_TYPE) {
        (void)pass_effects(c, n, f, (Generics){0}, tail);
    }
    return e;
}
Expr *check_call(Checker *c, const Node *n, Type want) {
    const Node *callee = required(n, R_CALLEE);
    while (callee->kind == N_PAREN) {
        callee = required(callee, R_INNER);
    }
    // What a field holds is called in parentheses, and what follows a dot with none is a method.
    const bool grouped = required(n, R_CALLEE)->kind == N_PAREN;
    const Node *indexed = NULL;
    if (has_types(callee)) {
        const Node *base = required(callee, R_BASE);
        // After the name of an item, with no parentheses around both, they are generic arguments,
        // and elsewhere an index.
        if (grouped || (base->kind != N_NAME && base->kind != N_FIELD) ||
            (base->kind == N_NAME && local_binding(c, token_text(c->syntax, base->first)))) {
            return call_value(c, n, callee);
        }
        indexed = callee;
        callee = base;
    }
    if (callee->kind == N_FIELD) {
        if (grouped) {
            return call_value(c, n, callee);
        }
        Expr *result = method_call(c, n, callee, want);
        if (result) {
            return result;
        }
    }
    if ((callee->kind != N_NAME && callee->kind != N_FIELD) ||
        (callee->kind == N_NAME && local_binding(c, token_text(c->syntax, callee->first)))) {
        return call_value(c, n, callee);
    }
    if (callee->kind == N_NAME && equals(spelling(c->syntax, callee->first), "Self")) {
        const Type owner = type_expression(c, callee);
        if (owner.kind == UNKNOWN) {
            return failed_call(c, n);
        }
        const Node *written = required(n, R_CALLEE);
        if (has_types(written)) {
            check_error(c, written, "this takes no generic arguments");
            return failed_call(c, n);
        }
        return construct(c, n, (Constructor){.type = owner, .base = callee}, want);
    }
    if (callee->kind == N_NAME &&
        (primitive(token_text(c->syntax, callee->first)).kind != UNKNOWN ||
         equals(spelling(c->syntax, callee->first), "Array"))) {
        check_error(c, required(n, R_CALLEE), "expected a function");
        return failed_call(c, n);
    }
    if (callee != required(n, R_CALLEE) && names_variant(c, callee)) {
        check_error(c, required(n, R_CALLEE), "this takes no generic arguments");
        return failed_call(c, n);
    }
    const Item *item = lookup_item(c->module, callee);
    if (!item || !item->node) {
        return failed_call(c, n);
    }
    if (type_name(item)) {
        Type owner = named_owner(c, item, required(n, R_CALLEE));
        if (owner.kind == STRUCT_TYPE) {
            return construct(c, n, (Constructor){.type = owner, .base = callee}, want);
        }
        if (owner.kind != UNKNOWN) {
            check_error(c, callee, "expected a function");
        }
        return failed_call(c, n);
    }
    if (item->node->kind == N_STRUCT) {
        return construct(
            c, n, (Constructor){.type = declared_type(c, item), .base = required(n, R_CALLEE)},
            want);
    }
    if (item->node->kind == N_COMPTIME_LET) {
        if (indexed) {
            return call_value(c, n, indexed);
        }
        compute_item(c, item, callee);
        if (!item->value.constant->value) {
            return failed_call(c, n);
        }
    }
    if (item->node->kind != N_FN) {
        check_error(c, required(n, R_CALLEE), "expected a function");
        return failed_call(c, n);
    }
    return invoke(c, n, item->value.function, (CallSite){.want = want});
}
