#include "check.h"
#include "instance.h"
#include <assert.h>

static const Type unit = {.kind = UNIT, .name = "()"}, unknown = {.name = "?"};

Expr *range_value(Checker *c, const Node *n, Type want) {
    const Node *start = child(n, R_START), *end = child(n, R_END);
    const Lang lang = !end                              ? LI_RANGE_FROM
                      : tag_of(n, R_LIMITS) == V_CLOSED ? LI_RANGE_INCLUSIVE
                                                        : LI_RANGE;
    const Item *item =
        require_lang(c->syntax, &c->checked->lang, lang, span_of(n), "this range is");
    if (!item || declared_type(c, item, n).kind == UNKNOWN) {
        return make_expr(c, n, STRUCT, unknown, NULL);
    }
    Record *record = item->value.record;
    const size_t count = end ? 2 : 1;
    if (record->count != count || record->generics.count != 1) {
        check_error(c, n, "the declared range has the wrong shape");
        return make_expr(c, n, STRUCT, unknown, NULL);
    }
    Type bound = unknown;
    if (!start) {
        bound = primitive("usize");
    } else if (is_lang(want, lang)) {
        bound = want.record->generics.args[0].type;
    } else if (end && hint(c, start).kind == UNKNOWN) {
        bound = hint(c, end);
    }
    Expr *first = start ? check_as(c, start, bound, GIVEN) : make_expr(c, n, LITERAL, bound, NULL);
    if (end) {
        first->next = check_as(c, end, first->type, GIVEN);
    }
    if (first->type.kind == UNKNOWN || first->type.kind == UNBOUND_INT ||
        first->type.kind == UNBOUND_FLOAT) {
        return make_expr(c, n, STRUCT, unknown, first);
    }
    Generics args = fresh_arguments(c->arena, record->generics);
    args.args[0].type = first->type;
    const Type type = record_instance(c->arena, record, args);
    first->label = &type.record->members[0];
    if (end) {
        first->next->label = &type.record->members[1];
    }
    return make_expr(c, n, STRUCT, type, first);
}

static Expr *name(Checker *c, const Node *n, Binding *binding) {
    Expr *e = make_expr(c, n, BINDING, binding->type, NULL);
    e->value.binding = binding;
    return e;
}
static Expr *field(Checker *c, const Node *n, Binding *range, size_t index) {
    const Member *m = &range->type.record->members[index];
    Expr *e = make_expr(c, n, PROJECT, m->type, name(c, n, range));
    e->value.member = m;
    return e;
}
static Expr *operation(Checker *c, const Node *n, Tag op, Expr *left, Expr *right) {
    assert(!left->next);
    left->next = right;
    const Type type = op >= V_ASSIGN ? unit : primitive("bool");
    Expr *e = make_expr(c, n, BINARY, type, left);
    e->value.op = op;
    return e;
}
static Expr *comparison(Checker *c, const Node *n, Binding *range, Tag op) {
    Expr *left = field(c, n, range, 0);
    return operation(c, n, op, left, field(c, n, range, 1));
}
static Expr *increment(Checker *c, const Node *n, Expr *place) {
    const Type type = place->type;
    Expr *one = make_expr(c, n, LITERAL, type, NULL);
    one->value.bits = 1;
    // The only nonzero value of i1 is -1.
    const Tag op = type.kind == SIGNED && type.bits == 1 ? V_SUB_ASSIGN : V_ADD_ASSIGN;
    return operation(c, n, op, place, one);
}
static Expr *counter(Checker *c, const Node *n, Expr *value) {
    Binding *b = bind_name(c, n->first, value->type);
    b->mutable = true;
    Expr *let = make_expr(c, n, LET, unit, value);
    let->value.binding = b;
    return let;
}
static Expr *body(Checker *c, const Node *n, Expr *item, Expr *update, Expr *cond) {
    Expr *let = let_pattern(c, n, required(n, R_PATTERN), item, item->type);
    let->next = update;
    while (update->next) {
        update = update->next;
    }
    update->next = check_as(c, required(n, R_BODY), unit, DISCARD);
    cond->next = make_expr(c, n, BLOCK, unit, let);
    return make_expr(c, n, WHILE, unit, cond);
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
    Expr *update = operation(c, n, V_ASSIGN, name(c, n, more), test);
    Expr *cond = name(c, n, more);
    cond->next = make_expr(c, n, BLOCK, unit, step);
    update->next = make_expr(c, n, IF, unit, cond);
    init->next = body(c, n, item, update, name(c, n, more));
    return make_expr(c, n, BLOCK, unit, init);
}
static Expr *positions(Checker *c, const Node *n, Binding *array) {
    const Type index_type = primitive("usize");
    Expr *init = counter(c, n, make_expr(c, n, LITERAL, index_type, NULL));
    Binding *index = init->value.binding;
    Expr *length = make_expr(c, n, SEQUENCE_LENGTH, index_type, deref(c, n, name(c, n, array)));
    Expr *cond = operation(c, n, V_LT, name(c, n, index), length);
    Expr *seq = deref(c, n, name(c, n, array));
    seq->next = name(c, n, index);
    Expr *element = make_expr(c, n, INDEX, *seq->type.element, seq);
    Expr *item = borrow(c, n, element, array->type.kind);
    Expr *step = increment(c, n, name(c, n, index));
    init->next = body(c, n, item, step, cond);
    return make_expr(c, n, BLOCK, unit, init);
}
Expr *for_loop(Checker *c, const Node *n) {
    const Node *source = required(n, R_ITERABLE);
    Expr *value = check_as(c, source, unknown, GIVEN);
    const Type type = value->type;
    Binding *outer = c->bindings;
    Loop *enclosing = c->loop;
    Loop loop = {0};
    c->loop = &loop;
    Binding *var = bind_name(c, n->first, type);
    Expr *each = NULL;
    if ((is_lang(type, LI_RANGE) || is_lang(type, LI_RANGE_INCLUSIVE)) && type.record->count == 2 &&
        (type.record->members[0].type.kind == SIGNED ||
         type.record->members[0].type.kind == UNSIGNED)) {
        each = count_range(c, n, var);
    } else if (reference(type) &&
               (type.element->kind == ARRAY_TYPE || type.element->kind == SLICE_TYPE)) {
        each = positions(c, n, var);
    } else if (type.kind != UNKNOWN && type.kind != NEVER) {
        check_error(
            c, source,
            combine(c->arena,
                    "`for` takes a range of integers, a reference to an array or a slice, or a "
                    "value whose type implements `Iterator` or `IntoIterator`, and this is `",
                    type.name, "`"));
    }
    c->loop = enclosing;
    c->bindings = outer;
    if (!each) {
        return make_expr(c, n, BLOCK, unknown, NULL);
    }
    Expr *binding = make_expr(c, n, BOUND, type, NULL);
    binding->value.binding = var;
    Expr *arm = match_arm(c, n, binding, each);
    arm->next = value;
    Expr *e = make_expr(c, n, MATCH, unit, arm);
    e->value.arity = 1;
    return e;
}
