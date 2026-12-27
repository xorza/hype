#include "comptime.h"
#include "inference.h"
#include "reflection.h"
#include "sema/drive/check.h"
#include "sema/resolve/traits.h"
#include "sema/types/instance.h"

static bool holds(Type type, Lang lang) {
    if (!is_lang(type, lang)) {
        return false;
    }
    const Record *r = record_of(type);
    return r->variant_count == 2 && r->variants[0].count == 1 &&
           r->variants[1].count == (lang == LI_RESULT ? 1U : 0U);
}
Expr *make_variant(Checker *c, const Node *n, Type type, size_t which, Expr *value) {
    const Variant *v = &record_of(type)->variants[which];
    if (value) {
        value->label = &record_of(type)->members[v->start];
    }
    Expr *e = make_expr(c, n, VARIANT, type, value);
    e->value.variant = v;
    return e;
}
// What the function or the closure being checked returns, as far as it is known.
Type result_type(const Checker *c) {
    return resolve_type(c->arena, c->function->result);
}
// Whether the function states a type that is wrong, which is told where it stands.
static bool returns_wrong_type(const Checker *c) {
    return !c->function->enclosing && !standalone_constant(c->function) &&
           result_type(c).kind == UNKNOWN;
}
// Whether what the closure being checked returns is told of: the type its place states is wrong, or
// an earlier exit was told that nothing states one.
bool told_result(const Checker *c) {
    const Function *f = c->function;
    return f->enclosing &&
           (f->misread_result || (f->result.kind != UNKNOWN && result_type(c).kind == UNKNOWN));
}
// Whether an exit leaves a closure with a `lang` that nothing states, or whose error nothing does.
static bool missing_result(Checker *c, Lang lang, const Token *site) {
    if (told_result(c)) {
        return true;
    }
    const Type type = result_type(c);
    const bool open_error =
        lang == LI_RESULT && holds(type, LI_RESULT) && record_of(type)->members[1].type.variable;
    if (!c->function->enclosing ||
        (type.kind != UNKNOWN && type.kind != INFER_TYPE && !open_error)) {
        return false;
    }
    abandon_inference(type);
    c->function->misread_result = true;
    diagnose(c->syntax,
             (Problem){
                 .span = site->span,
                 .text = type.kind == UNKNOWN
                             ? "this leaves the closure with an error or a `None`, and nothing "
                               "states what the closure returns: a function does, or a `fn` type "
                               "where it is written, as `let f: &fn() -> Option[i32] = ...`"
                             : "this leaves the closure with an error or a `None`, and nothing "
                               "states yet what the closure returns: the place that takes what its "
                               "call gives does, as `let x: Result[i32, Error] = ...`"});
    return true;
}
Expr *fail_expr(Checker *c, const Node *n) {
    const Type result = result_type(c);
    Expr *value = NULL;
    if (c->deferred) {
        diagnose(c->syntax,
                 (Problem){.span = n->first->span, .text = "`fail` cannot leave a deferred call"});
    }
    if (returns_wrong_type(c) || missing_result(c, LI_RESULT, n->first)) {
        // It is told of.
    } else if (!standalone_constant(c->function) && holds(result, LI_RESULT)) {
        const Type error = record_of(result)->members[1].type;
        Expr *given_error = check_as(c, required(n, R_VALUE), error, RETURNED);
        value = make_variant(c, n, result, 1, given_error);
    } else {
        diagnose(
            c->syntax,
            (Problem){.span = n->first->span,
                      .text = "`fail` returns an error, and what it leaves returns no `Result`"});
    }
    if (!value) {
        (void)check_as(c, required(n, R_VALUE), unknown_type(), INVALID_HINT);
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    return make_expr(c, n, RETURN, primitive("Never"), value);
}
Type success_type(Type result) {
    if (holds(result, LI_RESULT) || holds(result, LI_OPTION)) {
        return record_of(result)->members[0].type;
    }
    return result;
}
Expr *returned(Checker *c, const Node *n, Expr *e, Type want) {
    if (!same_type(want, result_type(c))) {
        return e;
    }
    // A closure whose result is not known yet has none that `fail` returns an error of.
    if (e->kind == VARIANT && holds(want, LI_RESULT) && !want.variable && could_be(want, e->type) &&
        e->value.variant->index == 1 && !variant_call(c, e->node)) {
        check_error(c, e->node, "an error is returned by `fail`, as `fail e` in place of `Err(e)`");
    }
    const Type inner = success_type(want);
    if (same_type(want, inner) || could_be(want, e->type)) {
        return e;
    }
    Expr *held = coerce(c, n, e, inner);
    if (held->type.kind != UNKNOWN && could_be(inner, held->type) &&
        equate(c->arena, inner, held->type)) {
        return make_variant(c, e->node, resolve_type(c->arena, want), 0, held);
    }
    return held;
}
Expr *checked_conversion(Checker *c, const Node *n, Type to, Expr *value) {
    const Item *item =
        require_lang(c->syntax, &c->checked->lang, LI_OPTION, span_of(n), "`checked_from` gives");
    if (!item || declared_type(c, item).kind == UNKNOWN ||
        item->value.record->generics.count != 1) {
        return make_expr(c, n, BLOCK, unknown_type(), NULL);
    }
    Generics g = fresh_arguments(c->arena, item->value.record->generics);
    g.args[0].type = to;
    const Type option = record_instance(c->arena, item->value.record, g);
    if (!holds(option, LI_OPTION)) {
        return make_expr(c, n, BLOCK, unknown_type(), NULL);
    }
    const Token *name = token_of(required(n, R_CALLEE), R_NAME);
    Binding *b = bind_name(c, name, value->type);
    c->bindings = b->outer;
    Expr *stmt = make_expr(c, n, LET, unit_type(), value);
    stmt->value.binding = b;
    Expr *arg = make_expr(c, n, BINDING, value->type, NULL);
    arg->value.binding = b;
    Expr *fits = make_expr(c, n, BUILTIN, primitive("bool"), arg);
    fits->value.operation.op = FITS;
    fits->value.operation.target = &record_of(option)->members[0].type;
    Expr *exact = make_expr(c, n, BUILTIN, to, arg);
    exact->value.operation.op = EXACT;
    fits->next = make_variant(c, n, option, 0, exact);
    fits->next->next = make_variant(c, n, option, 1, NULL);
    stmt->next = make_expr(c, n, IF, option, fits);
    return make_expr(c, n, BLOCK, option, stmt);
}

Expr *match_arm(Checker *c, const Node *n, Expr *pat, Expr *value) {
    pat->next = value;
    Expr *arm = make_expr(c, n, ARM, value->type, pat);
    (void)expand_patterns(c, arm, 1);
    return arm;
}
static Expr *field_pattern(Checker *c, const Node *n, const Expr *source, const Token *at,
                           Type type) {
    if (!at) {
        if (must_close(type)) {
            check_error(c, n,
                        combine(c->arena, "`catch _` drops the error, and `", type.name,
                                "` is must-close: `catch e` names it"));
        }
        return make_expr(c, n, WILD, type, NULL);
    }
    if (is_place(source) && !copyable(type)) {
        diagnose(
            c->syntax,
            (Problem){
                .span = at->span,
                .text = combine(
                    c->arena, "`", type.name,
                    "` is not copyable, and is taken out only of a value given with `.move()`")});
    }
    Expr *field = make_expr(c, n, BOUND, type, NULL);
    field->value.binding = bind_name(c, at, type);
    return field;
}
static Expr *field_value(Checker *c, const Node *n, const Expr *field) {
    Expr *value = make_expr(c, n, BINDING, field->type, NULL);
    value->value.binding = field->value.binding;
    return given(c, value, field->type, RETURNED);
}
static Expr *wrong_type(Checker *c, const Node *n, Expr *source) {
    const Type type = source->type;
    if (type.kind != UNKNOWN) {
        const char *message = n->kind == N_TRY ? "`?` takes an `Option` or a `Result`, and this is "
                              : n->kind == N_ELSE ? "`else` takes an `Option`, and this is "
                                                  : "`catch` takes a `Result`, and this is ";
        const char *suffix = holds(type, LI_RESULT)   ? ", which `catch _ { ... }` takes"
                             : holds(type, LI_OPTION) ? ", which `else` takes"
                                                      : "";
        check_error(c, required(n, R_VALUE),
                    combine(c->arena, message, type_phrase(c->arena, type), suffix));
    }
    const Node *handler = child(n, n->kind == N_CATCH ? R_HANDLER : R_OTHERWISE);
    if (handler) {
        (void)check_as(c, handler, unknown_type(), INVALID_HINT);
    }
    return make_expr(c, n, BLOCK, unknown_type(), source);
}
Expr *convert_error(Checker *c, const Node *n, Type expected, Expr *held) {
    if (unresolved_projection(held->type)) {
        delay_use(c, CONVERT_ERROR, held, expected);
        return held;
    }
    if (same_type(expected, held->type) ||
        ((expected.variable || held->type.variable) && equate(c->arena, expected, held->type))) {
        return held;
    }
    const Item *item =
        require_lang(c->syntax, &c->checked->lang, LI_FROM, span_of(n), "this operator calls");
    if (!item) {
        return held;
    }
    Trait *trait = item->value.trait;
    Function *method = trait->generics.count == 2 ? method_of(trait, "from") : NULL;
    if (method) {
        signature(c->checked, method);
        if (!method->invalid && method->generics.count == 2 && method->arity == 1) {
            Bound goal = {.trait = trait, .args = fresh_arguments(c->arena, trait->generics)};
            goal.args.args[0].type = expected;
            goal.args.args[1].type = held->type;
            if (check_requirement(c, n, &goal)) {
                Expr *converted = make_expr(c, n, CALL, expected, held);
                converted->value.callee = function_instance(c->arena, method, goal.args);
                (void)resolve_method(c->arena, converted->value.callee);
                return converted;
            }
            c->function->invalid = true;
            return held;
        }
    }
    const char *head = combine(c->arena, "`", expected.name, "` does not implement `From[");
    check_error(c, n, combine(c->arena, head, held->type.name, "]`"));
    return held;
}
static Expr *early_return(Checker *c, const Node *n, Type result, Expr *error) {
    Expr *held = error ? field_value(c, n, error) : NULL;
    if (held) {
        held = convert_error(c, n, record_of(result)->members[1].type, held);
    }
    return make_expr(c, n, RETURN, primitive("Never"), make_variant(c, n, result, 1, held));
}
Expr *split_fallible(Checker *c, const Node *n) {
    const Node *operand = required(n, R_VALUE);
    Expr *source = pattern_subject(c, check_as(c, operand, unknown_type(), PLACE));
    const Type type = source->type;
    if (!known_for(c, type, LI_NONE, operand)) {
        return make_expr(c, n, BLOCK, unknown_type(), source);
    }
    const bool option = holds(type, LI_OPTION);
    const bool result = holds(type, LI_RESULT);
    if ((!option && !result) || (n->kind == N_ELSE && !option) || (n->kind == N_CATCH && !result)) {
        return wrong_type(c, n, source);
    }
    const Token *op = n->last;
    if (n->kind == N_TRY) {
        const Lang expected = option ? LI_OPTION : LI_RESULT;
        if (returns_wrong_type(c) || missing_result(c, expected, op)) {
            return make_expr(c, n, BLOCK, unknown_type(), source);
        }
        if (standalone_constant(c->function) || !holds(result_type(c), expected)) {
            diagnose(c->syntax,
                     (Problem){.span = op->span,
                               .text = option ? "`?` on an `Option` returns its `None`, and what "
                                                "it leaves returns no `Option`"
                                              : "`?` on a `Result` returns its error, and what it "
                                                "leaves returns no `Result`"});
            return make_expr(c, n, BLOCK, unknown_type(), source);
        }
        if (c->deferred) {
            diagnose(c->syntax,
                     (Problem){.span = op->span, .text = "`?` cannot leave a deferred call"});
        }
    } else {
        op = operand->last + 1;
        while (op < n->last && op->kind != T_CATCH && op->kind != T_ELSE) {
            ++op;
        }
    }
    Binding *outer = c->bindings;
    const Type success = record_of(type)->members[0].type;
    Expr *field = field_pattern(c, n, source, op, success);
    Expr *present = make_variant(c, n, type, 0, field);
    Expr *first = match_arm(c, n, present, field_value(c, n, field));
    c->bindings = outer;
    const Token *name = n->kind == N_CATCH ? token_of(n, R_NAME) : op;
    Expr *error =
        result ? field_pattern(c, n, source, name, record_of(type)->members[1].type) : NULL;
    Expr *absent = make_variant(c, n, type, 1, error);
    Expr *other = NULL;
    if (n->kind == N_TRY) {
        other = early_return(c, n, result_type(c), error);
    } else {
        const Role role = n->kind == N_ELSE ? R_OTHERWISE : R_HANDLER;
        other = check_as(c, required(n, role), success, GIVEN);
    }
    c->bindings = outer;
    first->next = match_arm(c, n, absent, other);
    first->next->next = source;
    Expr *e = make_expr(c, n, MATCH, success, first);
    e->value.arity = 1;
    return e;
}
