#include "iteration.h"
#include "call.h"
#include "coverage.h"
#include "expect.h"
#include "expr.h"
#include "fallible.h"
#include "inference.h"
#include "pattern.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/loop_frame.h"
#include "sema/resolve/on_demand.h"
#include "sema/resolve/record.h"
#include "sema/resolve/requirements.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include <assert.h>

Lang range_kind(const Node *n) {
    return !child(n, R_END)                  ? LI_RANGE_FROM
           : tag_of(n, R_LIMITS) == V_CLOSED ? LI_RANGE_INCLUSIVE
                                             : LI_RANGE;
}
Expr *range_value(Checker *c, const Node *n, Expect expect) {
    const Node *start = child(n, R_START), *end = child(n, R_END);
    const Lang lang = range_kind(n);
    const Item *item =
        require_lang(c->syntax, &c->checked->lang, lang, span_of(n), "this range is");
    if (!item || declared_type(c, item).kind == UNKNOWN) {
        Expr *first = start ? check_as(c, start, of_part(expect, unknown_type(), GIVEN)) : NULL;
        if (end) {
            const Type beside = first ? first->type : primitive("usize");
            check_aside(c, end,
                        beside.kind == UNKNOWN ? wrong_place(PLACE) : expects(beside, GIVEN));
        }
        return wrong_expr(c, n, NULL);
    }
    Record *record = item->value.record;
    Type bound = unknown_type();
    if (!start) {
        bound = primitive("usize");
    } else if (is_lang(expect.want, lang)) {
        bound = named_record(expect.want)->generics.args[0].type;
    }
    if (bound.kind == NEVER) {
        bound = unknown_type();
    }
    Expr *first = start ? check_as(c, start, of_part(expect, bound, GIVEN))
                        : make_expr(c, n, LITERAL, bound, NULL);
    if (bound.kind != UNKNOWN && !could_be(bound, first->type)) {
        return wrong_expr(c, n, first);
    }
    if (end) {
        const Type beside = first->type.kind == NEVER ? bound : first->type;
        first->next = check_as(
            c, end, first->type.kind == UNKNOWN ? wrong_place(PLACE) : expects(beside, GIVEN));
    }
    // One of a `Never` fits what is stated, or what the other is.
    Type limit = first->type;
    if (limit.kind == NEVER && bound.kind != UNKNOWN) {
        limit = bound;
    } else if (limit.kind == NEVER && end) {
        limit = first->next->type;
    }
    if (limit.kind == UNKNOWN) {
        return wrong_expr(c, n, first);
    }
    Generics args = fresh_arguments(c->arena, record->generics);
    args.args[0].type = limit;
    const Type type = record_instance(c->arena, record, args);
    first->label = &record_of(type)->members[0];
    if (end) {
        first->next->label = &record_of(type)->members[1];
    }
    return make_expr(c, n, STRUCT, type, first);
}

static Expr *name(Checker *c, const Node *n, Binding *binding) {
    Expr *e = make_expr(c, n, BINDING, binding->type, NULL);
    e->value.binding = binding;
    return e;
}
static Expr *field(Checker *c, const Node *n, Binding *range, size_t index) {
    const Member *m = &record_of(range->type)->members[index];
    Expr *e = make_expr(c, n, PROJECT, m->type, name(c, n, range));
    e->value.member = m;
    return e;
}
static Expr *operator_expr(Checker *c, const Node *n, Tag op, Expr *left, Expr *right) {
    assert(!left->next);
    left->next = right;
    const Type type = op >= V_ASSIGN ? unit_type() : primitive("bool");
    Expr *e = make_expr(c, n, BINARY, type, left);
    e->value.op = op;
    return e;
}
static Expr *comparison(Checker *c, const Node *n, Binding *range, Tag op) {
    Expr *left = field(c, n, range, 0);
    return operator_expr(c, n, op, left, field(c, n, range, 1));
}
static Expr *increment(Checker *c, const Node *n, Expr *place) {
    const Type type = place->type;
    Expr *one = make_expr(c, n, LITERAL, type, NULL);
    one->value.bits = 1;
    // The only nonzero value of i1 is -1.
    const Tag op = type.kind == SIGNED && type.bits == 1 ? V_SUB_ASSIGN : V_ADD_ASSIGN;
    return operator_expr(c, n, op, place, one);
}
static Expr *counter(Checker *c, const Node *n, Expr *value) {
    Binding *b = bind_name(c, n->first, value->type);
    b->mutable = true;
    Expr *let = make_expr(c, n, LET, unit_type(), value);
    let->value.binding = b;
    return let;
}
static Expr *body(Checker *c, const Node *n, Expr *item, Expr *update, Expr *cond) {
    Expr *let = let_pattern(c, n, required(n, R_PATTERN), item, item->type);
    let->next = update;
    Expr *tail = let;
    while (tail->next) {
        tail = tail->next;
    }
    tail->next = check_as(c, required(n, R_BODY), expects(unit_type(), DISCARD));
    cond->next = statements(c, n, let);
    return make_expr(c, n, WHILE, unit_type(), cond);
}
static Expr *count_range(Checker *c, const Node *n, Binding *range) {
    range->mutable = true;
    Expr *item = field(c, n, range, 0);
    Expr *step = increment(c, n, field(c, n, range, 0));
    Expr *test = comparison(c, n, range, V_LT);
    if (is_lang(range->type, LI_RANGE)) {
        return body(c, n, item, step, test);
    }
    // Test before advancing so an inclusive loop can finish at the maximum integer.
    Expr *init = counter(c, n, comparison(c, n, range, V_LE));
    Binding *more = init->value.binding;
    Expr *update = operator_expr(c, n, V_ASSIGN, name(c, n, more), test);
    Expr *cond = name(c, n, more);
    cond->next = statements(c, n, step);
    update->next = make_expr(c, n, IF, unit_type(), cond);
    init->next = body(c, n, item, update, name(c, n, more));
    return statements(c, n, init);
}
// The array or the slice that `binding`, a loop's, is or refers to.
static Expr *items_in(Checker *c, const Node *n, Binding *binding) {
    Expr *held = name(c, n, binding);
    return reference(binding->type) ? deref(c, n, held) : held;
}
// The values of the array or the slice that `array` refers to, each lent, or, in a `gpu fn`, which
// has no such reference, copied, of one that is the array itself too.
static Expr *positions(Checker *c, const Node *n, Binding *array) {
    const Type position = index_type(c);
    const bool copies = stage_here(c) == V_GPU;
    Expr *init = counter(c, n, make_expr(c, n, LITERAL, position, NULL));
    Binding *index = init->value.binding;
    Expr *length = make_expr(c, n, SEQUENCE_LENGTH, position, items_in(c, n, array));
    Expr *cond = operator_expr(c, n, V_LT, name(c, n, index), length);
    Expr *seq = items_in(c, n, array);
    seq->next = name(c, n, index);
    Expr *element = make_expr(c, n, INDEX, *element_of(seq->type), seq);
    Expr *item =
        copies ? given(c, element, unknown_type(), GIVEN) : borrow(c, n, element, array->type.kind);
    Expr *step = increment(c, n, name(c, n, index));
    init->next = body(c, n, item, step, cond);
    return statements(c, n, init);
}
static Function *iterator_call(Checker *c, Type type, Lang lang, const char *method) {
    const Item *item = c->checked->lang.items[lang];
    if (!item || item->value.trait->generics.count != 1) {
        return NULL;
    }
    Trait *trait = item->value.trait;
    Bound goal = {.trait = trait, .args = fresh_arguments(c->arena, trait->generics)};
    goal.args.args[0].type = type;
    if (select_impl(c->arena, &goal).kind == MISSING) {
        return NULL;
    }
    Function *f = method_of(trait, method);
    if (!f) {
        return NULL;
    }
    signature(c->checked, f);
    if (f->invalid || f->generics.count != 1 || f->arity != 1) {
        return NULL;
    }
    Function *instance = function_instance(c->arena, f, goal.args);
    (void)resolve_method(c->arena, instance);
    return instance;
}
static Expr *iterate(Checker *c, const Node *n, Binding *var, Function *method) {
    const Type option = method->result;
    if (!is_lang(option, LI_OPTION) || record_of(option)->count != 1 ||
        record_of(option)->variant_count != 2) {
        return NULL;
    }
    var->mutable = true;
    Expr *receiver = borrow(c, n, name(c, n, var), MUT_REF);
    Expr *next = make_expr(c, n, CALL, option, receiver);
    next->value.callee = method;
    const Type item = record_of(option)->members[0].type;
    const Node *pattern = required(n, R_PATTERN);
    Expr *pat = check_pattern(c, pattern, item, c->bindings);
    record_match(c, make_expr(c, n, UNPACK, item, pat));
    Expr *some = make_variant(c, n, option, 0, pat);
    Expr *block = check_as(c, required(n, R_BODY), expects(unit_type(), DISCARD));
    Expr *arm = match_arm(c, n, some, block);
    Expr *none = make_variant(c, n, option, 1, NULL);
    arm->next = match_arm(c, n, none, make_expr(c, n, BREAK, primitive("Never"), NULL));
    arm->next->next = next;
    Expr *match = make_expr(c, n, MATCH, unit_type(), arm);
    match->value.arity = 1;
    return make_expr(c, n, LOOP, unit_type(), match);
}
// A loop whose value it goes through no way, which is told of: its pattern and its body are checked
// for what else is wrong.
static Expr *unlooped(Checker *c, const Node *n) {
    Binding *outer = c->bindings;
    LoopFrame frame = {.kind = RUNS, .outer = c->frame};
    c->frame = &frame;
    Expr *item = wrong_expr(c, n, NULL);
    (void)let_pattern(c, n, required(n, R_PATTERN), item, item->type);
    check_aside(c, required(n, R_BODY), expects(unit_type(), DISCARD));
    c->frame = frame.outer;
    c->bindings = outer;
    return wrong_expr(c, n, NULL);
}
// Tells that what `into_iter` gives, of the type `type`, is no `Iterator`.
static void refuse_iterator(Checker *c, const Node *n, Type type) {
    if (type.kind == TYPE_PARAM && type_parameter(type)->unread_bound) {
        // The bound may be what would say that it is one.
        return;
    }
    const Item *item =
        require_lang(c->syntax, &c->checked->lang, LI_ITERATOR, span_of(n), "this operator calls");
    if (item && item->value.trait->generics.count == 1) {
        Trait *trait = item->value.trait;
        Bound goal = {.trait = trait, .args = fresh_arguments(c->arena, trait->generics)};
        goal.args.args[0].type = type;
        (void)check_requirement(c, n, &goal);
    }
}
Expr *for_loop(Checker *c, const Node *n) {
    const Node *source = required(n, R_ITERABLE);
    Expr *value = check_expr(c, source, unknown_type());
    Type type = value->type;
    if (!known_for(c, type, LI_INTO_ITERATOR, source)) {
        return unlooped(c, n);
    }
    if (is_lang(type, LI_RANGE) || is_lang(type, LI_RANGE_INCLUSIVE)) {
        const Type limit = named_record(type)->generics.args[0].type;
        if (unbound_number(limit)) {
            type_needed(c, limit, source);
            return unlooped(c, n);
        }
        if (!known_for(c, limit, LI_NONE, source)) {
            return unlooped(c, n);
        }
    }
    Binding *outer = c->bindings;
    LoopFrame frame = {.kind = RUNS, .outer = c->frame};
    c->frame = &frame;
    Binding *var = bind_name(c, n->first, type);
    Expr *each = NULL;
    const bool range = (is_lang(type, LI_RANGE) || is_lang(type, LI_RANGE_INCLUSIVE)) &&
                       record_of(type)->count == 2;
    const TypeKind scalar = range ? record_of(type)->members[0].type.kind : type.kind;
    if (scalar == NEVER) {
        Expr *cond = make_expr(c, n, LITERAL, primitive("bool"), NULL);
        cond->value.bits = 1;
        each = body(c, n, range ? field(c, n, var, 0) : name(c, n, var), NULL, cond);
    } else if (range && (scalar == SIGNED || scalar == UNSIGNED)) {
        each = count_range(c, n, var);
    } else if ((stage_here(c) == V_GPU && type.kind == ARRAY_TYPE) ||
               (reference(type) &&
                (element_of(type)->kind == ARRAY_TYPE || element_of(type)->kind == SLICE_TYPE))) {
        each = positions(c, n, var);
    } else if (type.kind != UNKNOWN) {
        Function *next = iterator_call(c, type, LI_ITERATOR, "next");
        if (!next) {
            Function *convert = iterator_call(c, type, LI_INTO_ITERATOR, "into_iter");
            if (convert) {
                type = convert->result;
                value = make_expr(c, source, CALL, type, value);
                value->value.callee = convert;
                var->type = type;
                next = iterator_call(c, type, LI_ITERATOR, "next");
                if (!next) {
                    refuse_iterator(c, n, type);
                    type = unknown_type();
                }
            }
        }
        if (next) {
            each = iterate(c, n, var, next);
        }
        if (!next && type.kind != UNKNOWN) {
            check_error(
                c, source,
                COMBINE(c->arena,
                        "`for` takes a range of integers, a reference to an array or a slice, or a "
                        "value whose type implements `Iterator` or `IntoIterator`, and this is ",
                        type_phrase(c->arena, type)));
        }
    }
    c->frame = frame.outer;
    c->bindings = outer;
    if (!each) {
        return unlooped(c, n);
    }
    Expr *binding = make_expr(c, n, BOUND, type, NULL);
    binding->value.binding = var;
    Expr *arm = match_arm(c, n, binding, each);
    arm->next = value;
    Expr *e = make_expr(c, n, MATCH, unit_type(), arm);
    e->value.arity = 1;
    return e;
}
