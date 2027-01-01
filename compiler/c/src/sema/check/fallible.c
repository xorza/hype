#include "fallible.h"
#include "expect.h"
#include "expr.h"
#include "inference.h"
#include "overload.h"
#include "pattern.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/on_demand.h"
#include "sema/resolve/record.h"
#include "sema/resolve/requirements.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "sema/types/variance.h"
#include "sema/value/builtin.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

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
    return !c->function->enclosing && !c->function->constant && result_type(c).kind == UNKNOWN;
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
        lang == LI_RESULT && wraps(type, LI_RESULT) && record_of(type)->members[1].type.open;
    if (!c->function->enclosing ||
        (type.kind != UNKNOWN && type.kind != INFER_TYPE && !open_error)) {
        return false;
    }
    abandon_inference(type);
    c->function->misread_result = true;
    diagnose(c->syntax,
             (Problem){
                 .span = site->span,
                 .text = "this leaves the closure with an error or a `None`, and nothing states "
                         "what the closure returns: it does itself, as `|| -> Result<i32, Error> { "
                         "... }`"});
    return true;
}
// Whether the library tells of an error that leaves what is being checked: it is a `comptime` value
// or a run, which return none.
static bool tells(const Checker *c) {
    return c->function->constant || is_run(c->function);
}
static Lang teller_of(const Checker *c) {
    return is_run(c->function) ? LI_TEST_FAILED : LI_COMPTIME_FAILED;
}
// Whether an `error` that leaves a `comptime` value or a run at `at` is known, and the library
// tells of it.
static bool is_error_told(Checker *c, const Node *n, const Token *at, Type error) {
    const Function *f = c->function;
    const char *left = !is_run(f)                           ? "a `comptime` value"
                       : tag_of(f->node, R_KIND) == V_BENCH ? "a bench"
                                                            : "a test";
    const char *leaving = COMBINE(c->arena, "an error that leaves ", left, " is ");
    if (error.kind == UNKNOWN || !need_known(c, error, n)) {
        return false;
    }
    const char *why = COMBINE(c->arena, leaving, "printed by");
    const Item *show = require_lang(c->syntax, &c->checked->lang, LI_SHOW, at->span, why);
    if (!show || !require_lang(c->syntax, &c->checked->lang, teller_of(c), at->span, why)) {
        return false;
    }
    if (error.open) {
        return false;
    }
    if (is_run(f) && must_close(error)) {
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = COMBINE(c->arena, leaving, "dropped once it is printed, and `",
                                           error.name, "` is must-close")});
        return false;
    }
    const Bound goal = goal_for(c->arena, show->value.trait, error);
    if (select_impl(c->arena, &goal).kind == MISSING) {
        diagnose(c->syntax, (Problem){.span = at->span,
                                      .text = COMBINE(c->arena, leaving, "printed, and `",
                                                      error.name, "` has no impl of `Show`")});
        return false;
    }
    return true;
}
Expr *run_status(Checker *c, const Node *n, uint64_t status) {
    Expr *value = make_expr(c, n, LITERAL, c->function->result, NULL);
    value->value.bits = status;
    return value;
}
// The end of a `comptime` value or a run by `error`, which leaves it at `at`. The library is lent
// it to tell of it: it does not come back to a `comptime` value, and a run ends with the status 1.
static Expr *failed(Checker *c, const Node *n, const Token *at, Expr *error) {
    if (!is_error_told(c, n, at, resolve_type(c->arena, error->type))) {
        return wrong_expr(c, n, error);
    }
    Function *teller = lang_function(c->checked, teller_of(c));
    const bool run = is_run(c->function);
    Expr *lent = borrow(c, n, error, SHARED_REF);
    Expr *args = coerce(c, n, lent, teller->params[run].type);
    if (run) {
        Buffer text = {.arena = c->arena};
        write_location(&text, c->function, at->span);
        write_string(&text, ": error: ");
        Expr *place = make_expr(c, n, LITERAL, teller->params[0].type, NULL);
        place->value.text = (Text){.data = text.data, .length = text.length};
        place->next = args;
        args = place;
    }
    Expr *call = make_expr(c, n, CALL, teller->result, args);
    call->value.callee = teller;
    if (!run) {
        return call;
    }
    call->next = make_expr(c, n, RETURN, primitive("Never"), run_status(c, n, 1));
    return make_expr(c, n, BLOCK, primitive("Never"), call);
}
Expr *fail_expr(Checker *c, const Node *n) {
    if (in_deferred(c)) {
        diagnose(c->syntax,
                 (Problem){.span = n->first->span, .text = "`fail` cannot leave a deferred call"});
    }
    if (tells(c)) {
        return failed(c, n, n->first,
                      check_as(c, required(n, R_VALUE), expects(unknown_type(), GIVEN)));
    }
    const Type result = result_type(c);
    Expr *value = NULL;
    if (returns_wrong_type(c) || missing_result(c, LI_RESULT, n->first)) {
        // It is told of.
    } else if (wraps(result, LI_RESULT)) {
        const Type error = record_of(result)->members[1].type;
        Expr *given_error = check_as(c, required(n, R_VALUE), expects(error, RETURNED));
        value = make_variant(c, n, result, 1, given_error);
    } else {
        diagnose(
            c->syntax,
            (Problem){.span = n->first->span,
                      .text = "`fail` returns an error, and what it leaves returns no `Result`"});
    }
    if (!value) {
        check_aside(c, required(n, R_VALUE), wrong_place(PLACE));
        return wrong_expr(c, n, NULL);
    }
    return make_expr(c, n, RETURN, primitive("Never"), value);
}
const char *wrapper(Type result) {
    return wraps(result, LI_RESULT) ? "Ok" : "Some";
}
const char *wrapped_text(Checker *c, const Node *n, Expr *e, Type want) {
    want = resolve_type(c->arena, want);
    const Type inner = success_type(want);
    if (same_type(want, inner)) {
        return NULL;
    }
    const PlaceReach reach = reach_of(c, e);
    const bool is_given =
        !copyable(e->type) && (e->kind == TAKE || (is_place(e) && reach.kind == OWNED));
    const bool is_unit = e->type.kind == UNIT;
    Expr *lent = e->type.kind == MUT_REF ? given(c, e, inner, GIVEN) : e;
    const Expr *view = viewed(c, lent, inner);
    const Expr *held = view ? view : coerce(c, n, lent, inner);
    if (held->type.kind == UNKNOWN || !could_be(inner, held->type)) {
        return NULL;
    }
    const char *text = is_unit ? "()" : node_text(c->arena, c->syntax, e->node);
    return COMBINE(c->arena, "`", wrapper(want), "(", strchr(text, '\n') ? "…" : text,
                   is_given ? ".move())`" : ")`");
}
// The library's `Option` of a `type`, which what `gives` names does at `n`: unknown where it is
// none, which is told.
static Type option_of(Checker *c, const Node *n, Type type, const char *gives) {
    const Item *item = require_lang(c->syntax, &c->checked->lang, LI_OPTION, span_of(n), gives);
    if (!item || declared_type(c, item).kind == UNKNOWN ||
        item->value.record->generics.count != 1) {
        return unknown_type();
    }
    Generics g = fresh_arguments(c->arena, item->value.record->generics);
    g.args[0].type = type;
    const Type option = record_instance(c->arena, item->value.record, g);
    return wraps(option, LI_OPTION) ? option : unknown_type();
}
Expr *option_value(Checker *c, const Node *n, Type type, Expr *value, const char *gives) {
    const Type option = option_of(c, n, type, gives);
    return option.kind == UNKNOWN ? make_expr(c, n, LITERAL, option, NULL)
                                  : make_variant(c, n, option, value ? 0 : 1, value);
}
Expr *checked_conversion(Checker *c, const Node *n, Type to, Expr *value) {
    const Type option = option_of(c, n, to, "`checked_from` gives");
    if (option.kind == UNKNOWN) {
        return make_expr(c, n, BLOCK, option, NULL);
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
                        COMBINE(c->arena, "`catch _` drops the error, and `", type.name,
                                "` is must-close: `catch e` names it"));
        }
        return make_expr(c, n, WILD, type, NULL);
    }
    const PlaceReach reach = reach_of(c, source);
    if (reach.kind != NO_PLACE && !copyable(type)) {
        refuse_bound(c, at->span, type, reach);
    }
    Expr *field = make_expr(c, n, BOUND, type, NULL);
    field->value.binding = bind_name(c, at, type);
    if (at->kind == T_IDENT) {
        note_open(c, field->value.binding);
    }
    return field;
}
static Expr *bound_field(Checker *c, const Node *n, const Expr *field) {
    Expr *value = make_expr(c, n, BINDING, field->type, NULL);
    value->value.binding = field->value.binding;
    return value;
}
static Expr *field_value(Checker *c, const Node *n, const Expr *field) {
    return given(c, bound_field(c, n, field), field->type, RETURNED);
}
// Whether the `source` of a `?` is all of what the function returns: its error is that one, or
// states that of a closure that nothing else does, and its value is that one too, so nothing is
// taken apart. A place that is not copied stays as it is, which says itself that it is moved.
static bool handed_over(Checker *c, const Expr *source) {
    const Type type = resolve_type(c->arena, source->type), result = result_type(c);
    if (!wraps(type, LI_RESULT) || !wraps(result, LI_RESULT) ||
        (is_place(source) && (type.open || !copyable(type)))) {
        return false;
    }
    const Member *given = record_of(type)->members, *taken = record_of(result)->members;
    const Type error = resolve_type(c->arena, given[1].type);
    const Type returned = resolve_type(c->arena, taken[1].type);
    return !error.open && (returned.kind == INFER_TYPE || same_type(error, returned)) &&
           equate(c->arena, taken[0].type, given[0].type) && equate(c->arena, returned, error);
}
static Expr *wrong_type(Checker *c, const Node *n, Expr *source) {
    const Type type = source->type;
    if (type.kind != UNKNOWN) {
        const char *message = n->kind == N_TRY ? "`?` takes an `Option` or a `Result`, and this is "
                              : n->kind == N_ELSE ? "`else` takes an `Option`, and this is "
                                                  : "`catch` takes a `Result`, and this is ";
        const char *suffix = wraps(type, LI_RESULT)   ? ", which `catch _ { ... }` takes"
                             : wraps(type, LI_OPTION) ? ", which `else` takes"
                                                      : "";
        check_error(c, required(n, R_VALUE),
                    COMBINE(c->arena, message, type_phrase(c->arena, type), suffix));
    }
    const Node *handler = child_if_any(n, n->kind == N_CATCH ? R_HANDLER : R_OTHERWISE);
    if (handler) {
        check_aside(c, handler, wrong_place(PLACE));
    }
    return wrong_expr(c, n, source);
}
static Expr *convert_error(Checker *c, const Node *n, Type expected, Expr *held) {
    if (unresolved_projection(held->type)) {
        need_known(c, held->type, n);
        return held;
    }
    if (same_type(expected, held->type) ||
        ((expected.open || held->type.open) && equate(c->arena, expected, held->type))) {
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
    check_error(c, n,
                COMBINE(c->arena, "`", expected.name, "` does not implement `From<",
                        held->type.name, ">`"));
    return held;
}
static Expr *early_return(Checker *c, const Node *n, Type result, Expr *error) {
    Expr *held = error ? field_value(c, n, error) : NULL;
    if (held) {
        held = convert_error(c, n, record_of(result)->members[1].type, held);
    }
    return make_expr(c, n, RETURN, primitive("Never"), make_variant(c, n, result, 1, held));
}
void bare_exit(Checker *c, const Node *n) {
    check_error(c, n,
                "what gives no value stands in braces after an `else`, as `x else { "
                "return None }`");
}
// Tells of an `else` whose value stands in braces, and of one with no value that stands in none.
static void refuse_fallback(Checker *c, const Node *n, Type type) {
    const Node *held = only_expression(n);
    if (type.kind == NEVER) {
        if (n->kind != N_BLOCK) {
            bare_exit(c, n);
        }
    } else if (held && type.kind != UNKNOWN &&
               !(held->kind == N_BINARY && tag_of(held, R_OP) >= V_ASSIGN)) {
        check_error(c, n, "a value after an `else` takes no braces, as `x else 0`");
    }
}
Expr *split_fallible(Checker *c, const Node *n, Expect expect) {
    const Node *operand = required(n, R_VALUE);
    Expect whole = expects(unknown_type(), PLACE);
    whole.holds = &expect.want;
    const Type returned = result_type(c);
    if (n->kind == N_TRY && gives_result(expect.use)) {
        whole.handed = &returned;
    }
    Expr *read = check_as(c, operand, whole);
    if (n->kind == N_TRY && gives_result(expect.use) && handed_over(c, read)) {
        return hold_to(c, operand, read, expects(result_type(c), RETURNED));
    }
    Expr *source = pattern_subject(c, read);
    const Type type = source->type;
    if (!known_for(c, type, LI_NONE, operand)) {
        return wrong_expr(c, n, source);
    }
    const bool option = wraps(type, LI_OPTION);
    const bool result = wraps(type, LI_RESULT);
    if ((!option && !result) || (n->kind == N_ELSE && !option) || (n->kind == N_CATCH && !result)) {
        return wrong_type(c, n, source);
    }
    const Token *op = n->last;
    if (n->kind == N_TRY) {
        const Lang expected = option ? LI_OPTION : LI_RESULT;
        if (returns_wrong_type(c) || missing_result(c, expected, op)) {
            return wrong_expr(c, n, source);
        }
        if (tells(c) ? option : !wraps(result_type(c), expected)) {
            diagnose(c->syntax,
                     (Problem){.span = op->span,
                               .text = option ? "`?` on an `Option` returns its `None`, and what "
                                                "it leaves returns no `Option`"
                                              : "`?` on a `Result` returns its error, and what it "
                                                "leaves returns no `Result`"});
            return wrong_expr(c, n, source);
        }
        if (in_deferred(c)) {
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
        other = tells(c) ? failed(c, n, op, bound_field(c, n, error))
                         : early_return(c, n, result_type(c), error);
    } else {
        const Role role = n->kind == N_ELSE ? R_OTHERWISE : R_HANDLER;
        const Node *otherwise = required(n, role);
        other = check_as(c, otherwise,
                         success.kind == UNKNOWN ? of_part(expect, success, GIVEN)
                                                 : expects(success, GIVEN));
        if (n->kind == N_ELSE) {
            refuse_fallback(c, required(n, role), other->type);
        }
    }
    c->bindings = outer;
    first->next = match_arm(c, n, absent, other);
    first->next->next = source;
    Expr *e = make_expr(c, n, MATCH, success, first);
    e->value.arity = 1;
    return e;
}

Lang form_of(Type type) {
    return wraps(type, LI_RESULT) ? LI_RESULT : wraps(type, LI_OPTION) ? LI_OPTION : LI_NONE;
}
// Whether the end of the body gives the function's `Ok(())`.
static bool ends_by_itself(const Checker *c) {
    return c->function->gives == LI_RESULT &&
           resolve_type(c->arena, success_type(result_type(c))).kind == UNIT;
}
Expect end_expect(const Checker *c) {
    return expects(ends_by_itself(c) ? unknown_type() : result_type(c), ENDING);
}
Expr *ok_unit(Checker *c, const Node *n) {
    const Type result = result_type(c);
    if (!wraps(result, LI_RESULT) || !equate(c->arena, success_type(result), unit_type())) {
        return NULL;
    }
    return make_variant(c, n, resolve_type(c->arena, result), 0,
                        make_expr(c, n, LITERAL, unit_type(), NULL));
}
// Whether the last of an `if`, or of those after each `else` of it, is an `else`.
static bool ends_in_else(const Node *n) {
    while (n && n->kind == N_IF) {
        n = child(n, R_OTHERWISE);
    }
    return n != NULL;
}
// Whether what `n` gives is what a branch in it does, or a block.
static bool hands_place_on(const Node *n) {
    switch (n->kind) {
    case N_BLOCK:
    case N_UNSAFE:
    case N_WITH:
    case N_MATCH:
        return true;
    case N_IF:
        return child(n, R_OTHERWISE) != NULL;
    case N_COMPTIME: {
        const Node *inner = required(n, R_INNER);
        return inner->kind == N_MATCH || (inner->kind == N_IF && ends_in_else(inner));
    }
    default:
        return false;
    }
}
// How an `Option` or a `Result` is written: as `Some(v)` or `Ok(v)`, or as `None` or `Err(e)`.
typedef enum { UNWRITTEN, PRESENT, ABSENT } Written;
static Written written_as(const Checker *c, const Node *n, Lang of, const Node **value) {
    const Node *name = n->kind == N_CALL ? required(n, R_CALLEE) : n;
    if (name->kind != N_NAME && name->kind != N_VARIANT_NAME && name->kind != N_FIELD) {
        return UNWRITTEN;
    }
    const char *text = node_text(c->arena, c->syntax, name);
    const char *owner = of == LI_RESULT ? "Result." : "Option.";
    if (name->kind == N_VARIANT_NAME) {
        text += 1;
    } else if (!strncmp(text, owner, strlen(owner))) {
        text += strlen(owner);
    }
    const Node *args = n->kind == N_CALL ? child(n, R_ARGS) : NULL;
    if (args && !args->next && !strcmp(text, of == LI_RESULT ? "Ok" : "Some")) {
        *value = args;
        return PRESENT;
    }
    const bool absent = of == LI_RESULT ? n->kind == N_CALL && !strcmp(text, "Err")
                                        : n->kind != N_CALL && !strcmp(text, "None");
    return absent ? ABSENT : UNWRITTEN;
}
// Tells how the function gives what is at `value` in `e`, as `text` does before it and `after` past
// it.
static Expr *given_otherwise(Checker *c, Expr *e, const char *text, const Node *value,
                             const char *after) {
    const char *shown = value ? node_text(c->arena, c->syntax, value) : "";
    const Node *n = e->node;
    check_error(c, n, COMBINE(c->arena, text, strchr(shown, '\n') ? "…" : shown, after));
    abandon_inference(e->type);
    abandon_inference(result_type(c));
    return wrong_expr(c, n, e);
}
// Tells that `e` is given by a `return` of it as it is.
static Expr *lacks_return(Checker *c, const Node *n, Expr *e) {
    const char *of = c->function->gives == LI_RESULT ? "a `Result`" : "an `Option`";
    return given_otherwise(c, e, COMBINE(c->arena, of, " is given by a `return`: write `return "),
                           n, "`");
}
// The end of a body, `e`, which gives nothing: `Ok(())` after it where the function returns that.
static Expr *reach_end(Checker *c, const Node *n, Expr *e) {
    Expr *stmt = hold_to(c, n, e, expects(unknown_type(), DISCARD));
    if (stmt->type.kind == UNKNOWN) {
        return stmt;
    }
    Expr *value = ok_unit(c, n);
    if (!value) {
        return hold_to(c, n, stmt, expects(result_type(c), RETURNED));
    }
    if (n->kind != N_BLOCK || stmt->kind != BLOCK) {
        stmt->next = value;
        return make_expr(c, n, BLOCK, value->type, stmt);
    }
    Expr **tail = &stmt->first;
    while (*tail) {
        tail = &(*tail)->next;
    }
    *tail = value;
    stmt->type = value->type;
    return stmt;
}
Expr *give_result(Checker *c, const Node *n, Expr *e, Expect expect) {
    const Type result = result_type(c), type = e->type;
    if (type.kind == NEVER || type.kind == UNKNOWN) {
        return e;
    }
    const Lang of = c->function->gives;
    const Type held = resolve_type(c->arena, success_type(result));
    const bool value = expect.use == VALUE, ends = !value && ends_by_itself(c);
    if (of == LI_RESULT && is_lang(type, LI_RESULT) && !is_lang(held, LI_RESULT)) {
        return given_otherwise(c, e,
                               ends ? "the error of a `Result` is returned by a `?`: write `"
                                    : "a `return` takes the value of a `Result`: write `return ",
                               n, "?`");
    }
    if (value) {
        Expr *given_value = hold_to(c, n, e, expects(held, RETURNED));
        return given_value->type.kind == UNKNOWN
                   ? given_value
                   : make_variant(c, n, resolve_type(c->arena, result), 0, given_value);
    }
    if (type.kind == UNIT || ends) {
        return reach_end(c, n, e);
    }
    if (could_be(result, type)) {
        return lacks_return(c, n, e);
    }
    const char *wrapped = wrapped_text(c, n, e, result);
    if (wrapped && of == LI_OPTION) {
        return given_otherwise(c, e, "an `Option` is given by a `return`: write `return ", NULL,
                               wrapped + 1);
    }
    if (wrapped) {
        return lacks_return(c, n, e);
    }
    return hold_to(c, n, e, expects(result, RETURNED));
}
Expr *result_value(Checker *c, const Node *n, Expect expect) {
    while (n->kind == N_PAREN) {
        n = required(n, R_INNER);
    }
    if (hands_place_on(n)) {
        return infer_expression(c, n, expect);
    }
    const Type result = result_type(c);
    if (!form_of(result)) {
        // An earlier exit told what is wrong with it.
        return check_as(c, n, wrong_place(RETURNED));
    }
    const Lang of = c->function->gives;
    const Type held = resolve_type(c->arena, success_type(result));
    const bool value = expect.use == VALUE, ends = !value && ends_by_itself(c);
    const Node *inner = NULL;
    // `Ok(v)` is the value of a `Result` of a `Result`.
    const Written written =
        of == LI_RESULT && is_lang(held, LI_RESULT) ? UNWRITTEN : written_as(c, n, of, &inner);
    if (written != UNWRITTEN) {
        Expr *e = check_as(c, n, expects(result, RETURNED));
        // An `Err` is told of as one, but where no `fail` is taken yet.
        if (e->type.kind == UNKNOWN || (written == ABSENT && of == LI_RESULT)) {
            return e;
        }
        if (of == LI_OPTION) {
            return lacks_return(c, n, e);
        }
        assert(inner);
        if (inner->kind != N_UNIT) {
            return given_otherwise(c, e, "a `return` makes the `Ok` itself: write `return ", inner,
                                   "`");
        }
        return given_otherwise(c, e,
                               ends ? "the end of the body gives `Ok(())` by itself: leave it out"
                                    : "a `return` makes the `Ok` itself: write `return`",
                               NULL, "");
    }
    if (n->kind != N_TRY || (!value && !ends)) {
        // By the function, as what an earlier branch gave is all of its result.
        const Type want = ends ? unknown_type() : value ? held : result;
        return give_result(c, n, infer_expression(c, n, expects(want, RETURNED)), expect);
    }
    Expr *e = infer_expression(c, n, expects(value ? held : unknown_type(), expect.use));
    return same_type(e->type, result_type(c)) ? e : give_result(c, n, e, expect);
}
