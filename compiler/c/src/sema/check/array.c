#include "array.h"
#include "base/arena.h"
#include "call.h"
#include "expect.h"
#include "expr.h"
#include "inference.h"
#include "overload.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/generics.h"
#include "sema/types/dynamic.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/text.h"
#include "syntax/node.h"

bool can_unsize(Arena *arena, Type want, Type found) {
    if (want.kind == DYN_TYPE && found.kind != UNKNOWN &&
        (found.kind != DYN_TYPE || may_upcast(want, found))) {
        return true;
    }
    return want.kind == SLICE_TYPE && found.kind == ARRAY_TYPE &&
           equate(arena, *element_of(want), *element_of(found));
}
Expr *array_literal(Checker *c, const Node *n, const Node *values, Expect expect) {
    const Type want = expect.want;
    Type item =
        want.kind == ARRAY_TYPE || want.kind == SLICE_TYPE ? *element_of(want) : unknown_type();
    if (!values && item.kind == UNKNOWN && expect.state == SOUND) {
        check_error(c, n,
                    "nothing states the type of this array's values: state it, as `let a: "
                    "Array<u8, 0> = []`");
    }
    Expr *result = make_expr(c, n, ARRAY, unknown_type(), NULL);
    // Until a value that is no `Never`, which fits any type, states it. What is reported states
    // nothing of the values.
    const bool reported = item.kind == UNKNOWN && expect.state != SOUND;
    bool open = item.kind == UNKNOWN && !reported;
    Expr **tail = &result->first;
    size_t length = 0;
    for (const Node *p = values; p; p = p->next) {
        const bool invalid = !open && resolve_type(c->arena, item).kind == UNKNOWN;
        Expect of = of_part(expect, item, GIVEN);
        if (invalid) {
            of.state = MISPLACED;
        }
        Expr *value = check_as(c, p, of);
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
    if (!reported && item.kind != UNKNOWN) {
        check_element(c, n, resolve_type(c->arena, item));
        result->type =
            array_of(c->arena, item, (Argument){.type = primitive("usize"), .bits = length});
    }
    return result;
}
const Node *indices_of(Checker *c, const Node *arg) {
    const Node *first = index_list(arg);
    if (first && arg->kind == N_ARRAY) {
        check_error(c, arg, "several indices are listed in parentheses, as `g[(y, x)]`");
    }
    return first;
}
// What `base[(y, x)]` gives, whose indices start with `first`: `base[y][x]`.
static Expr *listed_index(Checker *c, const Node *n, Expr *base, const Node *first) {
    const Type of = base->type;
    Expr *value = base;
    bool is_right = true;
    size_t taken = 0;
    for (const Node *at = first; at; at = at->next) {
        Expr *position = check_expr(c, at, index_type(c));
        if (!is_right) {
            continue;
        }
        value->next = position;
        value = make_expr(c, n, INDEX, *element_of(value->type), value);
        ++taken;
        if (!at->next) {
            break;
        }
        is_right = known_for(c, value->type, LI_INDEX, n);
        const Type row = resolve_type(c->arena, value->type);
        if (is_right && row.kind != ARRAY_TYPE) {
            is_right = false;
            if (row.kind != UNKNOWN) {
                check_error(c, n,
                            COMBINE(c->arena, "`", of.name, "` takes ", numeral(c->arena, taken),
                                    taken == 1 ? " index" : " indices", " at most, and ",
                                    numeral(c->arena, node_count(first)), " are written"));
            }
        }
        value->type = row;
    }
    return is_right ? value : wrong_expr(c, n, NULL);
}
Expr *index_expr(Checker *c, const Node *n) {
    const Node *of = required(n, R_BASE);
    const Node *arg = required(n, R_INDEX);
    Expr *base = through_boxes(c, check_as(c, of, expects(unknown_type(), PLACE)));
    const Type type = base->type;
    if (type.kind == UNKNOWN) {
        return make_expr(c, n, INDEX, unknown_type(), base);
    }
    const bool range = arg->kind == N_RANGE;
    if (type.kind != SLICE_TYPE && type.kind != ARRAY_TYPE && !(range && type.kind == STR_TYPE)) {
        if (!builtin_operand(type) && type.kind != STR_TYPE) {
            return index_trait(c, n, base, arg);
        }
        const char *subject =
            unbound_number(type) ? type.name : COMBINE(c->arena, "`", type.name, "`");
        check_error(
            c, n, COMBINE(c->arena, subject, " is no array or slice, and has no values to index"));
        return make_expr(c, n, INDEX, unknown_type(), base);
    }
    const Type position = index_type(c);
    const Node *indices = indices_of(c, arg);
    if (indices) {
        return listed_index(c, n, base, indices);
    }
    if (!range) {
        base->next = check_expr(c, arg, position);
        return make_expr(c, n, INDEX, *element_of(type), base);
    }
    const Node *start = child(arg, R_START), *end = child(arg, R_END);
    Expr **tail = &base->next;
    if (start) {
        *tail = check_expr(c, start, position);
        tail = &(*tail)->next;
    }
    if (end) {
        *tail = check_expr(c, end, position);
    }
    Type slice = type.kind == ARRAY_TYPE ? slice_of(c->arena, *element_of(type)) : type;
    Expr *result = make_expr(c, n, SLICE, slice, base);
    result->value.op = tag_of(arg, R_LIMITS);
    return result;
}
