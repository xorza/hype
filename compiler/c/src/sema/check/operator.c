#include "operator.h"
#include "expect.h"
#include "expr.h"
#include "inference.h"
#include "number.h"
#include "overload.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/literal.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include <assert.h>

void wrong_operand(Checker *c, const Node *n, Type type) {
    const char *name = unbound_number(type) ? type.name : combine(c->arena, "`", type.name, "`");
    check_error(c, n, combine(c->arena, "this operator does not take ", name, ""));
}
// Whether the language's own operator, a comparison or of numbers, takes operands of `type`. One
// that is reported, or gives no value, is taken.
static bool takes(Tag op, Type type) {
    const bool compare = op >= V_EQ && op <= V_GE;
    const bool arithmetic = op == V_ADD || op == V_SUB || op == V_MUL || op == V_DIV;
    return type.kind == UNKNOWN || type.kind == NEVER || integer(type) ||
           type.kind == UNBOUND_INT || (compare && type.kind == CHARACTER) ||
           ((compare || arithmetic) && (type.kind == FLOAT || type.kind == UNBOUND_FLOAT)) ||
           ((op == V_EQ || op == V_NE) && type.kind == BOOLEAN);
}
// What the place of an operator's value, `want`, states of its first operand: where that is a type
// of the program, the operator is a trait's, which may take another.
static Type of_operand(Checker *c, Type want) {
    want = resolve_type(c->arena, want);
    return want.kind == INFER_TYPE || builtin_operand(want) ? want : unknown_type();
}
Expr *binary_expr(Checker *c, const Node *n, Type want) {
    const Tag op = tag_of(n, R_OP);
    const Node *left = required(n, R_LHS), *right = required(n, R_RHS);
    const bool compare = op >= V_EQ && op <= V_GE;
    const bool logic = op == V_AND || op == V_OR;
    const bool assign = op >= V_ASSIGN;
    const bool overloaded = !logic && op != V_ASSIGN;
    Type expected = compare || assign ? unknown_type() : of_operand(c, want);
    if (logic) {
        expected = primitive("bool");
    }
    // Beside a wrong place, which states a number's type, nothing is told of what an operand lacks.
    const bool misplaced = c->invalid_hint && !compare && !logic && !assign;
    const Expect operand = misplaced ? INVALID_HINT : PLACE;
    Expr *lhs = infer_expression(c, left, expected, operand);
    if (overloaded && !builtin_operand(lhs->type)) {
        return binary_trait(c, n, lhs);
    }
    // The operand beside it states a number's type.
    const bool stated = logic || (!assign && lhs->type.kind == NEVER);
    const bool beside_wrong = !stated && lhs->type.kind == UNKNOWN;
    Expect usage = op == V_ASSIGN ? (beside_wrong ? INVALID_GIVEN : GIVEN)
                   : beside_wrong ? INVALID_HINT
                                  : PLACE;
    Expr *rhs = infer_expression(c, right, stated ? expected : lhs->type, usage);
    if (overloaded && mixed_operator(c, op, lhs->type, rhs->type)) {
        return mixed_call(c, n, lhs, rhs);
    }
    // The operator is the number's own, whose type the place does state.
    lhs = hold_to(c, left, lhs, expected, operand);
    if (assign) {
        changeable(c, lhs, ASSIGN_VALUE);
        if ((lhs->kind == DEREF || lhs->kind == SLICE) && unsized(lhs->type)) {
            check_error(
                c, left,
                combine(
                    c->arena, "a `", lhs->type.name,
                    "` behind a reference is not replaced: how much it takes there is not known"));
        }
        if (op != V_ASSIGN && !takes(assignment_op(op), lhs->type)) {
            wrong_operand(c, left, lhs->type);
            usage = INVALID_HINT;
        }
    }
    const Type beside = stated ? expected : usage == INVALID_HINT ? unknown_type() : lhs->type;
    rhs = hold_to(c, right, rhs, beside, usage);
    lhs->next = rhs;
    Type type = !assign && lhs->type.kind == NEVER ? rhs->type : lhs->type;
    if (!logic && !assign && !takes(op, type)) {
        wrong_operand(c, left, type);
        type = unknown_type();
    }
    Type result = type;
    if (assign) {
        result = unit_type();
    } else if (compare || logic) {
        result = primitive("bool");
    }
    Expr *expr = make_expr(c, n, BINARY, result, lhs);
    expr->value.op = op;
    return expr;
}
static bool is_number(const Node *n) {
    while (n->kind == N_PAREN) {
        n = required(n, R_INNER);
    }
    if (n->kind == N_UNARY && tag_of(n, R_OP) == V_NEG) {
        n = required(n, R_OPERAND);
    }
    return n->kind == N_INT || n->kind == N_FLOAT;
}
Expr *unary_expr(Checker *c, const Node *n, Type want, Expect expect) {
    const Tag op = tag_of(n, R_OP);
    const Node *operand = required(n, R_OPERAND);
    if (op == V_NEG && (operand->kind == N_INT || operand->kind == N_FLOAT)) {
        return number_literal(c, n, want, NEGATIVE);
    }
    if (op == V_REF || op == V_REF_MUT) {
        Type hint_type = reference(want) || pointer(want) ? *element_of(want) : unknown_type();
        // What is lent as a `fn` or a `dyn` is of a type of its own.
        if (hint_type.kind == FUNCTION_TYPE || hint_type.kind == DYN_TYPE) {
            hint_type = unknown_type();
        }
        const Expect usage = invalid_place(expect) ? INVALID_HINT : PLACE;
        // It is the reference that is held to its place, as one to an array is taken where a slice
        // is stated.
        const bool number = hint_type.kind == SLICE_TYPE && is_number(operand);
        Expr *place = infer_expression(c, operand, number ? unknown_type() : hint_type, usage);
        place = hold_to(c, operand, place, unknown_type(), usage);
        if (place->type.kind == UNKNOWN) {
            if (op == V_REF_MUT) {
                changeable(c, place, BORROW_VALUE);
            }
            return make_expr(c, n, BORROW, unknown_type(), place);
        }
        const PlaceReach reach = reach_of(c, place);
        if (place->type.kind == FUNCTION_TYPE && reach.kind != BEHIND_REFERENCE &&
            reach.kind != BEHIND_POINTER) {
            check_error(c, n,
                        "a `fn` held by value is called once, and is not lent: a `&fn` is "
                        "called any number of times");
            return make_expr(c, n, BORROW, unknown_type(), place);
        }
        return borrow(c, n, place, op == V_REF ? SHARED_REF : MUT_REF);
    }
    if (op == V_DEREF_MUT) {
        check_error(c, n,
                    "`*mut` writes a type: `&mut x` is taken where a `*mut T` is, and `*x` "
                    "reads what `x` refers to");
        Expr *none = make_expr(c, operand, LITERAL, unknown_type(), NULL);
        return make_expr(c, n, DEREF, unknown_type(), none);
    }
    if (op == V_DEREF) {
        Expr *arg = check_as(c, operand, unknown_type(), PLACE);
        if (!known_for(c, arg->type, LI_NONE, operand)) {
            return make_expr(c, n, DEREF, unknown_type(), arg);
        }
        return deref(c, n, arg);
    }
    if (op != V_NEG && op != V_NOT) {
        return no_value(c, n);
    }
    const Expect usage = c->invalid_hint ? INVALID_HINT : PLACE;
    want = of_operand(c, want);
    Expr *arg = infer_expression(c, operand, want, usage);
    if (!builtin_operand(arg->type)) {
        return unary_trait(c, n, arg);
    }
    arg = hold_to(c, operand, arg, want, usage);
    const Type type = arg->type;
    if (type.kind != UNKNOWN && type.kind != NEVER &&
        (op == V_NEG ? type.kind != SIGNED && type.kind != FLOAT && !unbound_number(type)
                     : !integer(type) && type.kind != UNBOUND_INT && type.kind != BOOLEAN)) {
        wrong_operand(c, arg->node, type);
        arg->type = unknown_type();
    } else if (op == V_NEG && unbound_number(type)) {
        // Whether it has a sign is known once its type is.
        delay_use(c, NEGATE_VALUE, arg, unknown_type());
    }
    Expr *e = make_expr(c, n, UNARY, arg->type, arg);
    e->value.op = op;
    return e;
}
