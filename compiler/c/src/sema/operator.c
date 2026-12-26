#include "inference.h"
#include <assert.h>
#include <string.h>

static const Type unit = {.kind = UNIT, .bits = 0, .name = "()"},
                  boolean = {.kind = BOOLEAN, .bits = 1, .name = "bool"},
                  unknown = {.kind = UNKNOWN, .bits = 0, .name = "?"};
void wrong_operand(Checker *c, const Node *n, Type type) {
    const char *name = unbound_number(type) ? type.name : combine(c->arena, "`", type.name, "`");
    check_error(c, n, combine(c->arena, "this operator does not take ", name, ""));
}
Expr *binary_expr(Checker *c, const Node *n, Type want, Expect expect) {
    const Tag op = tag_of(n, R_OP);
    const Node *left = required(n, R_LHS), *right = required(n, R_RHS);
    const bool compare = op >= V_EQ && op <= V_GE;
    const bool logic = op == V_AND || op == V_OR;
    const bool assign = op >= V_ASSIGN;
    const bool overloaded = !logic && op != V_ASSIGN;
    Type expected = compare || assign || expect == DISCARD ? unknown : want;
    if (logic) {
        expected = boolean;
    }
    Expr *lhs = infer_expression(c, left, expected, PLACE);
    if (overloaded && !builtin_operand(lhs->type)) {
        return binary_trait(c, n, lhs);
    }
    // The operand beside it states a number's type.
    const bool stated = logic || (!assign && lhs->type.kind == NEVER);
    const Expect usage = lhs->type.kind == UNKNOWN ? INVALID_HINT : op == V_ASSIGN ? GIVEN : PLACE;
    Expr *rhs = infer_expression(c, right, stated ? expected : lhs->type, usage);
    if (overloaded && mixed_operator(c, op, lhs->type, rhs->type)) {
        return mixed_call(c, n, lhs, rhs);
    }
    // The operator is the number's own, whose type the place does state.
    lhs = hold_to(c, left, lhs, expected, PLACE);
    const Type beside = stated ? expected : lhs->type;
    rhs = hold_to(c, right, rhs, beside, usage);
    if (op == V_ASSIGN && usage == INVALID_HINT) {
        rhs = given(c, rhs, beside, GIVEN);
    }
    const bool diverges = !assign && lhs->type.kind == NEVER;
    lhs->next = rhs;
    if (assign) {
        changeable(c, lhs, ASSIGN_VALUE);
        if ((lhs->kind == DEREF || lhs->kind == SLICE) && unsized(lhs->type)) {
            check_error(
                c, left,
                combine(
                    c->arena, "a `", lhs->type.name,
                    "` behind a reference is not replaced: how much it takes there is not known"));
        }
    }
    const Tag operation = op > V_ASSIGN ? assignment_op(op) : op;
    const bool arithmetic =
        operation == V_ADD || operation == V_SUB || operation == V_MUL || operation == V_DIV;
    Type type = diverges ? rhs->type : lhs->type;
    if (!logic && op != V_ASSIGN && type.kind != UNKNOWN && type.kind != NEVER && !integer(type) &&
        type.kind != UNBOUND_INT && !(compare && type.kind == CHARACTER) &&
        !((compare || arithmetic) && (type.kind == FLOAT || type.kind == UNBOUND_FLOAT)) &&
        !((op == V_EQ || op == V_NE) && type.kind == BOOLEAN)) {
        wrong_operand(c, left, type);
        type = unknown;
    }
    Type result = type;
    if (assign) {
        result = unit;
    } else if (compare || logic) {
        result = boolean;
    }
    Expr *expr = make_expr(c, n, BINARY, result, lhs);
    expr->value.op = op;
    return expr;
}
Expr *unary_expr(Checker *c, const Node *n, Type want, Expect expect) {
    const Tag op = tag_of(n, R_OP);
    const Node *operand = required(n, R_OPERAND);
    if (op == V_NEG && (operand->kind == N_INT || operand->kind == N_FLOAT)) {
        return number_literal(c, n, want, expect, NEGATIVE);
    }
    if (op == V_REF || op == V_REF_MUT) {
        Type hint_type = reference(want) || pointer(want) ? *element_of(want) : unknown;
        // What is lent as a `fn` or a `dyn` is of a type of its own.
        if (hint_type.kind == FUNCTION_TYPE || hint_type.kind == DYN_TYPE) {
            hint_type = unknown;
        }
        const Expect usage = expect == INVALID_HINT ? INVALID_HINT : PLACE;
        Expr *place = check_as(c, operand, hint_type, usage);
        if (place->type.kind == UNKNOWN) {
            return make_expr(c, n, BORROW, unknown, place);
        }
        if (place->type.kind == FUNCTION_TYPE && !behind_reference(place)) {
            check_error(c, n,
                        "a `fn` held by value is called once, and is not lent: a `&fn` is "
                        "called any number of times");
            return make_expr(c, n, BORROW, unknown, place);
        }
        return borrow(c, n, place, op == V_REF ? SHARED_REF : MUT_REF);
    }
    if (op == V_DEREF_MUT) {
        check_error(c, n,
                    "`*mut` writes a type: `&mut x` is taken where a `*mut T` is, and `*x` "
                    "reads what `x` refers to");
        Expr *none = make_expr(c, operand, LITERAL, unknown, NULL);
        return make_expr(c, n, DEREF, unknown, none);
    }
    if (op == V_DEREF) {
        Expr *arg = check_as(c, operand, unknown, PLACE);
        if (!known_for(c, arg->type, LI_NONE, operand)) {
            return make_expr(c, n, DEREF, unknown, arg);
        }
        return deref(c, n, arg);
    }
    if (op != V_NEG && op != V_NOT) {
        return no_value(c, n);
    }
    const Type expected = expect == DISCARD ? unknown : want;
    Expr *arg = infer_expression(c, operand, expected, PLACE);
    if (!builtin_operand(arg->type)) {
        return unary_trait(c, n, arg);
    }
    arg = hold_to(c, operand, arg, expected, PLACE);
    const Type type = arg->type;
    if (type.kind != UNKNOWN && type.kind != NEVER &&
        (op == V_NEG ? type.kind != SIGNED && type.kind != FLOAT && !unbound_number(type)
                     : !integer(type) && type.kind != UNBOUND_INT && type.kind != BOOLEAN)) {
        wrong_operand(c, arg->node, type);
        arg->type = unknown;
    } else if (op == V_NEG && unbound_number(type)) {
        // Whether it has a sign is known once its type is.
        delay_use(c, NEGATE_VALUE, arg, unknown);
    }
    Expr *e = make_expr(c, n, UNARY, arg->type, arg);
    e->value.op = op;
    return e;
}
