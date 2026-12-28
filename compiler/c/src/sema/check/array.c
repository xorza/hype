#include "inference.h"
#include "sema/drive/check.h"
#include "sema/types/dynamic.h"

bool can_unsize(Arena *arena, Type want, Type found) {
    if (want.kind == DYN_TYPE && found.kind != UNKNOWN &&
        (found.kind != DYN_TYPE || may_upcast(want, found))) {
        return true;
    }
    return want.kind == SLICE_TYPE && found.kind == ARRAY_TYPE &&
           equate(arena, *element_of(want), *element_of(found));
}
static bool allowed(Checker *c, const Node *at, Type item) {
    if (must_close(item)) {
        check_error(c, at,
                    combine(c->arena, "`", item.name,
                            "` is must-close, and an array holds no must-close values: no pattern "
                            "takes one apart"));
        return false;
    }
    return true;
}
Type read_array(Checker *c, const Node *n) {
    if (n->kind == N_ARRAY) {
        const Node *element = child(n, R_ITEMS);
        if (!element || element->next) {
            check_error(c, n, "expected a type");
            return unknown_type();
        }
        return slice_of(c->arena, read_type(c, element));
    }
    const Node *element = child(n, R_ARGS);
    if (!element || !element->next || element->next->next) {
        size_t count = 0;
        for (const Node *p = element; p; p = p->next) {
            ++count;
        }
        Buffer msg = {.arena = c->arena};
        write_string(
            &msg,
            "`Array` takes the type of its values and their number, as `Array[u8, 64]`, and ");
        decimal(&msg, count);
        write_string(&msg, count == 1 ? " is written" : " are written");
        repeat(&msg, 0, 1);
        check_error(c, n, msg.data);
        return unknown_type();
    }
    // What it needs of its values is known with their number.
    const bool indirect = c->indirect;
    c->indirect = true;
    const Type item = read_type(c, element);
    c->indirect = indirect;
    Argument length = {0};
    if (!read_generic_value(c, element->next, primitive("usize"), &length)) {
        Type wrong = unknown_type();
        if (length.type.kind != UNKNOWN) {
            // However many it has, it holds values of its element.
            Type *held = NEW(c->arena, Type, 1);
            *held = item;
            wrong.data.element = held;
        }
        return wrong;
    }
    if (!c->collect && item.kind == UNKNOWN) {
        return item;
    }
    if (!allowed(c, n, item)) {
        return unknown_type();
    }
    const Type array = array_of(c->arena, item, length);
    if (!indirect) {
        read_held(c, array);
    }
    return array;
}
Expr *array_literal(Checker *c, const Node *n, Type want, Expect expect) {
    const Node *values = child(n, R_ITEMS);
    Type item =
        want.kind == ARRAY_TYPE || want.kind == SLICE_TYPE ? *element_of(want) : unknown_type();
    if (!values && item.kind == UNKNOWN && !invalid_place(expect)) {
        check_error(c, n,
                    "nothing states the type of this array's values: state it, as `let a: "
                    "Array[u8, 0] = []`");
    }
    Expr *result = make_expr(c, n, ARRAY, unknown_type(), NULL);
    // Until a value that is no `Never`, which fits any type, states it. What is reported states
    // nothing of the values.
    const bool reported = item.kind == UNKNOWN && invalid_place(expect);
    bool open = item.kind == UNKNOWN && !reported;
    Expr **tail = &result->first;
    size_t length = 0;
    for (const Node *p = values; p; p = p->next) {
        const bool invalid = !open && resolve_type(c->arena, item).kind == UNKNOWN;
        const Expect usage = invalid_place(expect) || invalid ? INVALID_GIVEN : GIVEN;
        Expr *value = check_as(c, p, item, usage);
        if (open && value->type.kind != NEVER) {
            item = value->type;
            open = false;
        }
        *tail = value;
        tail = &value->next;
        ++length;
    }
    if (open && values) {
        item = result->first->type;
    }
    if (!reported && item.kind != UNKNOWN && allowed(c, n, resolve_type(c->arena, item))) {
        result->type =
            array_of(c->arena, item, (Argument){.type = primitive("usize"), .bits = length});
    }
    return result;
}
Expr *index_expr(Checker *c, const Node *n, Type want) {
    const Node *of = required(n, R_BASE);
    const Node *arg = child(n, R_ARGS);
    Expr *base = NULL;
    if (of->kind == N_ARRAY && want.kind != UNKNOWN) {
        Type array = arg && arg->kind == N_RANGE ? want : slice_of(c->arena, want);
        base = array_literal(c, of, array, PLACE);
    } else {
        base = through_boxes(c, check_as(c, of, unknown_type(), PLACE));
    }
    const Type type = base->type;
    if (type.kind == UNKNOWN) {
        return make_expr(c, n, INDEX, unknown_type(), base);
    }
    if (!arg || arg->next) {
        check_error(c, n,
                    "an array is indexed by one position, as `a[i]`, or one range, as `a[i..j]`");
        return make_expr(c, n, INDEX, unknown_type(), base);
    }
    const bool range = arg->kind == N_RANGE;
    if (type.kind != SLICE_TYPE && type.kind != ARRAY_TYPE && !(range && type.kind == STR_TYPE)) {
        if (!builtin_operand(type) && type.kind != STR_TYPE) {
            return index_trait(c, n, base, arg);
        }
        const char *subject =
            unbound_number(type) ? type.name : combine(c->arena, "`", type.name, "`");
        check_error(
            c, n,
            combine(c->arena, subject, " is no array or slice, and has no values to index", ""));
        return make_expr(c, n, INDEX, unknown_type(), base);
    }
    const Type position = primitive("usize");
    if (!range) {
        base->next = check_as(c, arg, position, GIVEN);
        return make_expr(c, n, INDEX, *element_of(type), base);
    }
    const Node *start = child(arg, R_START), *end = child(arg, R_END);
    Expr **tail = &base->next;
    if (start) {
        *tail = check_as(c, start, position, GIVEN);
        tail = &(*tail)->next;
    }
    if (end) {
        *tail = check_as(c, end, position, GIVEN);
    }
    Type slice = type.kind == ARRAY_TYPE ? slice_of(c->arena, *element_of(type)) : type;
    Expr *result = make_expr(c, n, SLICE, slice, base);
    result->value.op = tag_of(arg, R_LIMITS);
    return result;
}
