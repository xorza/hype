#include "expr.h"
#include "array.h"
#include "base/arena.h"
#include "call.h"
#include "choose.h"
#include "closure.h"
#include "comptime.h"
#include "construct.h"
#include "effects.h"
#include "expect.h"
#include "fallible.h"
#include "format.h"
#include "inference.h"
#include "iteration.h"
#include "match.h"
#include "names.h"
#include "number.h"
#include "operator.h"
#include "overload.h"
#include "place.h"
#include "reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/brought.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/declare.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/path.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/type_name.h"
#include "sema/resolve/type_read.h"
#include "sema/types/dynamic.h"
#include "sema/types/layout.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/type_pair.h"
#include "sema/types/variance.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "variant.h"
#include <assert.h>
#include <string.h>

void check_error(Checker *c, const Node *n, const char *message) {
    diagnose(c->syntax, (Problem){.span = span_of(n), .text = message});
}
void name_error(Checker *c, const Token *at, const char *reason) {
    diagnose(c->syntax,
             (Problem){.span = at->span,
                       .text = combine(c->arena, "`", token_text(c->syntax, at), reason)});
}
Expr *check_expr(Checker *c, const Node *n, Type want) {
    return check_as(c, n, want, GIVEN);
}
// Keeps `e` as it is now, for what the body holds is asked of what is wrong in it too.
static void set_aside(Checker *c, const Expr *e) {
    if (c->function) {
        Expr *kept = NEW(c->arena, Expr, 1);
        *kept = *e;
        kept->next = c->function->aside;
        c->function->aside = kept;
    }
}
void check_aside(Checker *c, const Node *n, Type want, Expect expect) {
    set_aside(c, check_as(c, n, want, expect));
}
void mismatch(Checker *c, const Node *n, Type want, const char *found) {
    const char *prefix = combine(c->arena, "expected ", type_phrase(c->arena, want), ", found ");
    check_error(c, n, combine(c->arena, prefix, found, ""));
}
bool require_type(Checker *c, const Node *n, Type want, Type actual) {
    if (actual.kind == UNKNOWN) {
        abandon_inference(resolve_type(c->arena, want));
        return true;
    }
    if (actual.kind == NEVER) {
        return true;
    }
    // Before anything is given up on here.
    const bool reported = holds_error(want, 0) || holds_error(actual, 0);
    if (want.open || actual.open) {
        if (equate(c->arena, want, actual)) {
            if (reported && want.kind != UNKNOWN) {
                // What is wrong in one would have stated what is still open in the other.
                abandon_inference(resolve_type(c->arena, want));
                abandon_inference(resolve_type(c->arena, actual));
            }
            return true;
        }
        want = resolve_type(c->arena, want);
        actual = resolve_type(c->arena, actual);
        if (c->function && (unresolved_projection(want) || unresolved_projection(actual)) &&
            (want.kind == actual.kind || want.kind == TYPE_PARAM || actual.kind == TYPE_PARAM)) {
            delay_type(c, n, want, actual);
            return true;
        }
        const bool of_number = unbound_number(want) || unbound_number(actual);
        if (of_number) {
            mismatch(c, n, want, type_phrase(c->arena, actual));
        }
        // A mismatch in a nested type already explains why its arguments have no type.
        if (want.kind != INFER_TYPE && !unbound_number(want)) {
            abandon_inference(want);
        }
        if (actual.kind != INFER_TYPE) {
            abandon_inference(actual);
        }
        if (of_number) {
            return false;
        }
    }
    const Type target = without_reference(want);
    if (target.kind == FUNCTION_TYPE && signature_of(target)->result.kind == UNKNOWN) {
        return true;
    }
    if ((reported && could_be(want, actual)) || unbound_number(want) || unbound_number(actual) ||
        want.kind == UNKNOWN || actual.kind == UNKNOWN || same_type(want, actual)) {
        return true;
    }
    type_mismatch(c, n, want, actual);
    return false;
}
void type_mismatch(Checker *c, const Node *n, Type want, Type actual) {
    if (is_closure(want) && is_closure(actual)) {
        check_error(c, n,
                    "this closure is not the one the other values are, and each is of a type "
                    "of its own: a place of the type `&fn` holds any");
        return;
    }
    const TypePair pair = type_pair(c->arena, c->checked, want, actual);
    const char *made = is_lang(actual, LI_FMT) ? ", whose text `String.from` makes" : "";
    const char *start = combine(c->arena, "expected ", pair.first, ", found ");
    const Problem problem = {.span = span_of(n),
                             .text = combine(c->arena, start, pair.second, made)};
    diagnose(c->syntax, with_note(c->arena, problem, pair.note));
}
size_t node_count(const Node *nodes) {
    size_t total = 0;
    for (const Node *n = nodes; n; n = n->next) {
        total++;
    }
    return total;
}
Expr *make_expr(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first) {
    return new_expr(c->arena, n, kind, type, first);
}
Expr *statements(Checker *c, const Node *n, Expr *first) {
    Expr *block = make_expr(c, n, BLOCK, unit_type(), first);
    block->value.statements_only = true;
    return block;
}
Expr *builtin_expr(Checker *c, const Node *n, Builtin op, Type result, Expr *value) {
    Expr *e = make_expr(c, n, BUILTIN, result, value);
    e->value.operation.op = op;
    return e;
}
bool stands_for_value(const Checker *c, const Node *n) {
    if (n->kind != N_NAME) {
        return false;
    }
    const char *name = token_text(c->syntax, n->first);
    const Parameter *param = parameter_named(c->generics, name);
    return local_binding(c, name) || turn_named(c, n) ||
           (param && (param->node->kind == N_TYPE_PARAM || param->node->kind == N_VALUE_PARAM));
}
// What stands before an index or before types: a value, an item, or what is reported as neither.
typedef struct {
    enum { WRONG_BASE, VALUE_BASE, ITEM_BASE } kind;
    const Item *item;
} Base;
static Base base_of(Checker *c, const Node *base) {
    const ItemPath path = read_path(c, base);
    const Item *item = path.item;
    const char *name = token_text(c->syntax, base->first);
    if (path.kind == PATH_BODY || (base->kind != N_NAME && !item)) {
        return (Base){.kind = VALUE_BASE};
    }
    if (item ? item->node->kind == N_EXTERN_LET ||
                   (item->node->kind == N_COMPTIME_LET && !type_name(item))
             : implicit_variant(spelling(c->syntax, base->first)) != LI_NONE) {
        return (Base){.kind = VALUE_BASE};
    }
    if (!item && !strcmp(name, "Self")) {
        if (type_expression(c, base).kind == UNKNOWN) {
            return (Base){0};
        }
    } else if (item || (primitive(name).kind == UNKNOWN && strcmp(name, "Array") != 0)) {
        item = item_at_path(c->module, base, path);
        if (!item) {
            return (Base){0};
        }
    }
    if (item && type_name(item) && named_type(c, item, base).kind == UNKNOWN) {
        return (Base){0};
    }
    return (Base){.kind = ITEM_BASE, .item = item};
}
static Expr *indexed(Checker *c, const Node *n) {
    const Base base = base_of(c, required(n, R_BASE));
    if (base.kind == VALUE_BASE) {
        return index_expr(c, n);
    }
    if (base.kind == ITEM_BASE) {
        check_error(c, n, "types stand in `< >`, as `Vec<u8>`: in `[ ]` stands one index");
    }
    return make_expr(c, n, LITERAL, unknown_type(), NULL);
}
static Expr *with_types(Checker *c, const Node *n, Type want) {
    const Base base = base_of(c, required(n, R_BASE));
    if (base.item && base.item->node->kind == N_FN) {
        return check_closure(c, n, want, base.item->value.function);
    }
    if (base.kind == ITEM_BASE) {
        check_error(c, n, "expected a value");
    } else if (base.kind == VALUE_BASE &&
               check_as(c, required(n, R_BASE), unknown_type(), INVALID_HINT)->type.kind !=
                   UNKNOWN) {
        check_error(c, n, TYPES_OF_VALUE);
    }
    return make_expr(c, n, LITERAL, unknown_type(), NULL);
}
static Expr *library_variable(Checker *c, const Node *n, Function *address) {
    signature(c->checked, address);
    if (!c->in_unsafe) {
        check_error(c, n, "a variable of a library is read and written in an `unsafe` block");
    }
    if (!pointer(address->result)) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Expr *call = make_expr(c, n, CALL, address->result, NULL);
    call->value.callee = address;
    return make_expr(c, n, DEREF, *element_of(address->result), call);
}

// What `item`, which `n` names, is as a value.
static Expr *item_value(Checker *c, const Node *n, const Item *item, Type want) {
    const NodeKind kind = item->node->kind;
    if (kind == N_COMPTIME_LET && !type_name(item)) {
        return computed(c, item->value.constant, n);
    }
    if (kind == N_EXTERN_LET) {
        return library_variable(c, n, item->value.function);
    }
    if (kind == N_FN) {
        return check_closure(c, n, want, item->value.function);
    }
    if (kind == N_EFFECT) {
        return effect_value(c, n, item->value.trait);
    }
    if (!type_name(item) || named_type(c, item, n).kind != UNKNOWN) {
        check_error(c, n, "expected a value");
    }
    return make_expr(c, n, LITERAL, unknown_type(), NULL);
}
static Expr *field_value(Checker *c, const Node *n, Type want) {
    const ItemPath path = read_path(c, n);
    if (path.module) {
        const Item *item = item_at_path(c->module, n, path);
        return item ? item_value(c, n, item, want) : make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (n->last->kind == T_MOVE || n->last->kind == T_DROP) {
        const char *written = copy_text(c->arena, span_text(c->syntax, span_of(n)));
        check_error(
            c, n,
            combine(c->arena,
                    combine(c->arena, "`", token_text(c->syntax, n->last), "` is called: `"),
                    written, "()`"));
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Expr *constant = associated_value(c, n);
    if (constant) {
        return constant;
    }
    const Node *of = required(n, R_BASE);
    if (of->kind == N_GENERIC) {
        const Node *head = required(of, R_BASE);
        const Item *item = read_path(c, head).item;
        if (item && item->node->kind == N_FN) {
            of = head;
        }
    }
    Expr *base = check_as(c, of, unknown_type(), PLACE);
    const Node *written = base->node;
    base = auto_deref(c, base);
    if (!known_for(c, base->type, LI_NONE, written)) {
        return make_expr(c, n, PROJECT, unknown_type(), base);
    }
    base = owner_of_fields(c, base);
    if (!known_fields(c, n, base->type)) {
        return make_expr(c, n, PROJECT, unknown_type(), base);
    }
    const FoundMember found = find_member(c, base->type, token_of(n, R_NAME));
    const Member *field = found.is_seen ? found.member : NULL;
    Expr *e = make_expr(c, n, PROJECT, field ? field->type : unknown_type(), base);
    e->value.member = field;
    return e;
}
static Expr *name_value(Checker *c, const Node *n, Type want) {
    const char *name = token_text(c->syntax, n->first);
    if ((!strcmp(name, "test") || !strcmp(name, "bench")) && c->function->constant &&
        condition_operand(c->function->node, n)) {
        Expr *value = make_expr(c, n, LITERAL, primitive("bool"), NULL);
        value->value.bits = 0;
        return value;
    }
    Binding *b = local_binding(c, name);
    const Parameter *param = parameter_named(c->generics, name);
    if (!b && param && param->node->kind == N_VALUE_PARAM) {
        Argument arg = c->generics.args[param->index];
        // Of one whose type is wrong, which is told of, nothing is known.
        const Type type = param->invalid_bound ? unknown_type() : param->value_type;
        Expr *value = make_expr(c, n, PARAM_VALUE, type, NULL);
        if (arg.symbol) {
            value->value.parameter = arg.symbol;
        } else {
            value->kind = LITERAL;
            if (arg.text) {
                value->value.text = arg.text->value.text;
            } else {
                value->value.bits = arg.bits;
            }
        }
        return value;
    }
    if (!b) {
        if (!strcmp(name, "Self")) {
            const Type owner = type_expression(c, n);
            if (record_if_any(owner) || owner.kind == TYPE_PARAM) {
                check_error(c, n, "expected a value");
            } else if (owner.kind != UNKNOWN) {
                self_is_no_struct(c, n, owner);
            }
            return make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
        const ItemPath path = read_path(c, n);
        if (path.item || path.kind == PATH_LANG || path.kind == PATH_WRONG) {
            const Item *item = item_at_path(c->module, n, path);
            return item ? item_value(c, n, item, want)
                        : make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
        if (path.kind == PATH_BODY || !strcmp(name, "Array") || primitive(name).kind != UNKNOWN) {
            check_error(c, n, "expected a value");
        } else {
            not_declared(c->module, n->first);
        }
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (b->constant) {
        return computed(c, b->constant, n);
    }
    if (c->function->constant && b->function != c->function) {
        check_error(c, n,
                    combine(c->arena, "`", b->name,
                            "` is no comptime value: it is known only as the program runs"));
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (b->payload) {
        const char *start =
            combine(c->arena, "`", b->name,
                    "` is no value: it stands for all that a variant holds, read by `");
        check_error(c, n, combine(c->arena, start, b->name, ".field<name>()`"));
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Expr *e = make_expr(c, n, BINDING, b->type, NULL);
    e->value.binding = b;
    return e;
}
static const char *wait_refusal(Checker *c) {
    const Function *f = c->function;
    if (in_deferred(c)) {
        return "what is deferred does not wait";
    }
    if (f->enclosing) {
        return f->waits ? NULL : "the closure that calls it is not: one is written `async ||`";
    }
    if (!f->node || (f->node->kind != N_FN && f->node->kind != N_TEST)) {
        return "nothing waits as the program is compiled";
    }
    if (f->waits) {
        return NULL;
    }
    const char *name = copy_text(c->arena, spelling(c->syntax, token_of(f->node, R_NAME)));
    if (f->node->kind == N_TEST) {
        name = combine(c->arena, "\"", name, "\"");
    }
    return combine(c->arena, "`", name, "`, which calls it, is not");
}

static Expr *wait_call(Checker *c, const Node *node, Type want) {
    const bool awaited = node->kind == N_AWAIT;
    const Node *call = awaited ? required(node, R_VALUE) : node;
    if (call->kind != N_CALL) {
        return check_expr(c, call, want);
    }
    const Asked *around = c->asked;
    Expr *value = constructed_value(c, call, want);
    if (!value) {
        value = check_call(c, call, want);
    }
    hold_to_named(c, call, around, value);
    if (value->kind != CALL && value->kind != CALL_FN) {
        if (!awaited || value->type.kind == UNKNOWN) {
            return value;
        }
        check_error(
            c, node,
            "`.await()` stands after a call of an `async` function, and this makes a value");
    } else {
        const Function *callee = value->value.callee;
        if (!callee) {
            return value;
        }
        const char *why = NULL;
        if (callee->waits) {
            why = wait_refusal(c);
            if (!why && !awaited) {
                why = "is called with `.await()` after the call";
            }
        } else if (awaited) {
            why = "is called with no `.await()`";
        }
        if (!why) {
            return value;
        }
        const Function *def = callee->origin ? callee->origin : callee;
        const char *name =
            value->kind == CALL_FN ? "this `fn`" : combine(c->arena, "`", def->name, "`");
        check_error(c, node,
                    combine(c->arena, name,
                            callee->waits ? " is `async`, and " : " is not `async`, and ", why));
    }
    return make_expr(c, node, LITERAL, unknown_type(), NULL);
}

// Each form of more than a few lines has a function of its own: expressions nest through this one,
// and a compiler that does not optimize gives every form of a function room in its frame.
static Expr *check_inner(Checker *c, const Node *n, Type want, Expect expect) {
    if (c->function->node && c->function->node->kind == N_ATTRIBUTE &&
        n == required(c->function->node, R_VALUE)) {
        Expr *made = attribute_value(c, n, want);
        if (made) {
            return made;
        }
    }
    if (n->kind == N_FIELD) {
        Expr *property = reflected_value(c, n);
        if (property) {
            return property;
        }
    }
    if (n->kind == N_FIELD || n->kind == N_VARIANT_NAME || n->kind == N_NAME) {
        Expr *made = constructed_value(c, n, want);
        if (made) {
            return made;
        }
    }
    switch (n->kind) {
    case N_BLOCK:
        return check_block(c, n, want, expect);
    case N_UNSAFE: {
        check_unsafe(c->module, n->first->span);
        const bool previous = c->in_unsafe;
        c->in_unsafe = true;
        Expr *body = check_block(c, required(n, R_BODY), want, expect);
        c->in_unsafe = previous;
        return body;
    }
    case N_WITH:
        return with_effect(c, n, want, expect);
    case N_COMPTIME:
        return comptime_expr(c, n, want, expect);
    case N_COMPTIME_LET:
        return local_constant(c, n);
    case N_COMPTIME_CHECK:
        return local_check(c, n);
    case N_LET:
        return let_statement(c, n);
    case N_ARRAY:
        return array_literal(c, n, want, expect);
    case N_INDEX:
        return indexed(c, n);
    case N_GENERIC:
        return with_types(c, n, want);
    case N_TUPLE:
        return tuple_value(c, n, want);
    case N_FIELD:
        return field_value(c, n, want);
    case N_NAME:
        return name_value(c, n, want);
    case N_PAREN:
        return check_inner(c, required(n, R_INNER), want, expect);
    case N_UNIT:
        return make_expr(c, n, LITERAL, unit_type(), NULL);
    case N_INT:
    case N_FLOAT:
        return number_literal(c, n, want, POSITIVE);
    case N_CLOSURE:
        return check_closure(c, n, want, NULL);
    case N_STR:
        return check_string(c, n, want);
    case N_CHAR: {
        Expr *e = make_expr(c, n, LITERAL, primitive("char"), NULL);
        e->value.bits = token_character(n->first);
        return e;
    }
    case N_TRUE:
    case N_FALSE: {
        Expr *e = make_expr(c, n, LITERAL, primitive("bool"), NULL);
        e->value.bits = n->kind == N_TRUE;
        return e;
    }
    case N_CALL:
    case N_AWAIT:
        return wait_call(c, n, want);
    case N_UNARY:
        return unary_expr(c, n, want, expect);
    case N_MATCH:
        return match_expr(c, n, want, expect);
    case N_IS:
        return check_condition(c, n, false);
    case N_BINARY:
        if (tag_of(n, R_OP) == V_AND) {
            return check_condition(c, n, false);
        }
        return binary_expr(c, n, want);
    case N_IF:
        return if_expr(c, n, want, expect);
    case N_FOR:
        return for_loop(c, n);
    case N_REST:
        rest_outside_pattern(c, n);
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    case N_RANGE:
        return range_value(c, n, want);
    case N_WHILE:
    case N_LOOP:
        return while_loop(c, n);
    case N_BREAK:
    case N_CONTINUE:
        return leave_loop(c, n);
    case N_TRY:
    case N_ELSE:
    case N_CATCH:
        return split_fallible(c, n);
    case N_FAIL:
        return fail_expr(c, n);
    case N_RETURN:
        return return_expr(c, n);
    case N_DEFER:
        return defer_call(c, n);
    default:
        return no_value(c, n);
    }
}
Expr *infer_expression(Checker *c, const Node *n, Type want, Expect expect) {
    Type inner = want;
    if (expect == RETURNED && same_type(want, result_type(c))) {
        const Node *written = n;
        while (written->kind == N_PAREN) {
            written = required(written, R_INNER);
        }
        if (written->kind == N_CALL) {
            c->returned_call = written;
        }
    }
    if (inner.kind == INFER_TYPE) {
        inner = unknown_type();
    }
    const bool previous = c->invalid_hint;
    if (invalid_place(expect)) {
        c->invalid_hint = true;
    } else if (want.kind != UNKNOWN || expect == PLACE || expect == DISCARD) {
        c->invalid_hint = false;
    }
    Expr *e = check_inner(c, n, inner, expect);
    e->type = resolve_type(c->arena, e->type);
    c->invalid_hint = previous;
    if (invalid_place(expect)) {
        // There is no parameter or field layout to lower this value into.
        c->function->invalid = true;
        if (expect == INVALID_HINT) {
            abandon_inference(e->type);
        }
    }
    if (oversized(e->type.nested)) {
        check_error(c, n, "the type of this is " OVERSIZED);
        e->type = unknown_type();
    }
    if (incomplete_layout(e->type)) {
        c->function->invalid = true;
    }
    return e;
}
static void check_discard(Checker *c, const Node *at, Type type) {
    if (type.kind != UNIT && type.kind != UNKNOWN && type.kind != NEVER && !unbound_number(type)) {
        check_error(c, at, "this value is not used: `.drop()` discards it");
    }
}
// Whether what it gives is what a block or an arm in it gives, which was checked as it was read.
static bool gives_inner(const Expr *e) {
    return (e->kind == CHOSEN && e->type.kind != UNIT) ||
           (e->kind == MATCH && (e->node->kind == N_MATCH || e->node->kind == N_WITH)) ||
           e->kind == UNPACK ||
           (e->kind == BLOCK && e->node->kind == N_BLOCK && e->type.kind != UNIT) ||
           (e->kind == IF && e->first->next->next);
}
Expr *check_tail(Checker *c, const Node *n, Type want, Expect expect) {
    Expr *e = check_as(c, n, want, expect);
    return expect == PLACE && !gives_inner(e) ? given(c, e, unknown_type(), GIVEN) : e;
}
Expr *check_as(Checker *c, const Node *n, Type want, Expect expect) {
    const Type stated = want;
    // What is discarded is held to nothing.
    want = expect == DISCARD ? unknown_type() : resolve_type(c->arena, want);
    if (want.kind == UNKNOWN && stated.kind != UNKNOWN && expect == GIVEN) {
        // What was to say its type is reported.
        expect = INVALID_GIVEN;
    }
    return hold_to(c, n, infer_expression(c, n, want, expect), want, expect);
}
// `e` as a value of `want`, or NULL where it is none, which is told of at `at`.
static Expr *fitted(Checker *c, const Node *n, const Node *at, Expr *e, Type want) {
    Expr *held = coerce(c, n, e, want);
    if (!could_be(want, held->type)) {
        const Type found = resolve_type(c->arena, held->type);
        const char *phrase = type_phrase(c->arena, found);
        const char *wrapped = wrapped_text(c, n, held, want);
        if (wrapped) {
            mismatch(c, at, want, combine(c->arena, phrase, ": write ", wrapped));
            abandon_inference(resolve_type(c->arena, want));
            abandon_inference(found);
            return NULL;
        }
    }
    return require_type(c, at, want, held->type) ? held : NULL;
}
// Whether `e`, which is given to a place of the type `want`, is a value that is not copied and is
// of another type, which is told: `.move()` would not make it fit. A type with no size of its own
// and a closure where a `fn` is taken are lent, which `given` tells. What a `dyn` asks of the value
// of a `Box` with its allocator is asked once that is given away.
static bool given_other(Checker *c, const Node *n, const Expr *e, Type want, Expect expect) {
    const Type type = e->type;
    if (want.kind == INFER_TYPE || !is_place(e) || type.kind == MUT_REF || unsized(type) ||
        (type.open ? !never_copied(type) : copyable(type)) ||
        (is_closure(type) &&
         (expect == RETURNED || without_reference(want).kind == FUNCTION_TYPE)) ||
        (is_lang(type, LI_BOX) && boxed_type(want).kind == DYN_TYPE &&
         could_be(box_allocator(want), box_allocator(type)))) {
        return false;
    }
    Expr *tried = NEW(c->arena, Expr, 1);
    *tried = *e;
    return !fitted(c, n, n, tried, want);
}
// Whether a call gives `e`, or what stands in it for that: a `?` or an `.await()` after one.
static bool of_call(const Expr *e) {
    const NodeKind kind = e->node->kind;
    return (kind == N_CALL || kind == N_TRY || kind == N_AWAIT) && e->kind != TAKE;
}
Expr *hold_to(Checker *c, const Node *n, Expr *e, Type want, Expect expect) {
    want = resolve_type(c->arena, want);
    if (gives_inner(e)) {
        if (want.kind == INFER_TYPE) {
            require_type(c, n, want, e->type);
        } else if (e->type.kind == UNKNOWN) {
            // What is wrong in it is told, and nothing of what it is beside.
            abandon_inference(want);
        }
        return e;
    }
    while (n->kind == N_PAREN) {
        n = required(n, R_INNER);
    }
    if (n->kind == N_AWAIT) {
        n = required(n, R_VALUE);
    } else if (n->kind == N_UNSAFE) {
        n = required(n, R_BODY);
    }
    const Node *at = e->kind == TAKE ? e->node : n;
    if ((expect == DISCARD || (expect == RETURNED && want.kind == UNIT)) && must_close(e->type)) {
        check_error(c, at, "this value is must-close, and is neither closed nor passed on here");
        return e;
    }
    if (expect == DISCARD) {
        if (e->type.kind == INFER_TYPE || unresolved_projection(e->type)) {
            need_known(c, e->type, at);
        } else if (e->type.kind == MUT_REF && of_call(e)) {
            // Lent, so nothing is lost with it.
            return make_expr(c, n, DROP, unit_type(), e);
        } else {
            check_discard(c, at, e->type);
            if (e->type.kind != UNIT && e->type.kind != NEVER && !unbound_number(e->type)) {
                // What a branch beside it does not state is not asked for either.
                e->type = unknown_type();
                c->function->invalid = true;
            }
        }
        return e;
    }
    if (expect == INVALID_GIVEN || expect == INVALID_RETURNED) {
        const Type type = e->type;
        e = given(c, e, unknown_type(), expect == INVALID_GIVEN ? GIVEN : RETURNED);
        abandon_inference(type);
    } else if (expect != PLACE && expect != INVALID_HINT) {
        if (given_other(c, n, e, want, expect)) {
            set_aside(c, e);
            e->type = unknown_type();
            return e;
        }
        e = given(c, e, want, expect);
        Expr *view = viewed(c, e, want);
        e = view ? view : e;
    }
    if (expect == PLACE && can_unsize(c->arena, want, e->type)) {
        return e;
    }
    Expr *held = fitted(c, n, at, e, want);
    if (held) {
        return held;
    }
    set_aside(c, e);
    e->type = unknown_type();
    return e;
}
Expr *coerce(Checker *c, const Node *n, Expr *e, Type want) {
    const Node *at = e->kind == TAKE ? e->node : n;
    if (pointer(want) && want.kind != e->type.kind && (reference(e->type) || pointer(e->type)) &&
        (want.kind == RAW_PTR || e->type.kind == MUT_REF) &&
        equate(c->arena, *element_of(want), *element_of(e->type))) {
        return make_expr(c, n, TO_POINTER, resolve_type(c->arena, want), e);
    }
    if (reference(want) && want.kind == e->type.kind) {
        assert(element_if_any(want));
        assert(element_if_any(e->type));
        if (element_of(want)->kind == DYN_TYPE &&
            !is_effect(object_bound(*element_of(want))->trait) &&
            !same_type(*element_of(want), *element_of(e->type)) && !unsized(*element_of(e->type))) {
            return erase_reference(c, at, want, e);
        }
        if (element_of(want)->kind == SLICE_TYPE &&
            can_unsize(c->arena, *element_of(want), *element_of(e->type))) {
            return make_expr(c, n, UNSIZE, want, e);
        }
    }
    // A closure that is given away is no reference to one.
    if (e->kind != TAKE || !reference(want)) {
        e = coerce_closure(c, at, e, want);
    }
    // Whether a `fn` or a `dyn` is one of another type is asked once what each is of is one.
    const Type held = boxed_type(want).kind == UNKNOWN ? without_reference(want) : boxed_type(want);
    if (want.open && (held.kind == FUNCTION_TYPE || held.kind == DYN_TYPE)) {
        (void)equate(c->arena, want, e->type);
        want = resolve_type(c->arena, want);
    }
    return fit_dynamic(c, at, want, e);
}
