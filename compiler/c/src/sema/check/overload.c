#include "overload.h"
#include "array.h"
#include "base/arena.h"
#include "call.h"
#include "dispatch.h"
#include "expect.h"
#include "expr.h"
#include "inference.h"
#include "iteration.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/on_demand.h"
#include "sema/resolve/requirements.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/text.h"
#include "syntax/node.h"
#include <assert.h>

bool builtin_operand(Type type) {
    switch (type.kind) {
    case UNKNOWN:
    case NEVER:
    case BOOLEAN:
    case CHARACTER:
    case SIGNED:
    case UNSIGNED:
    case FLOAT:
    case UNBOUND_INT:
    case UNBOUND_FLOAT:
        return true;
    default:
        return false;
    }
}

// What the operator `tag` calls where a type of the program, `type`, is its operand: in a `gpu fn`
// the function of the GPU's trait, but for a parameter that a bound holds to a number, which has
// the GPU's own operator.
static Operator called_on(Checker *c, Tag tag, Type type) {
    const Operator on_gpu = gpu_operator_of(tag);
    return stage_here(c) == V_GPU && on_gpu.name && numbers_bounding(c, type) == LI_NONE
               ? on_gpu
               : operator_of(tag);
}

static Function *operator_decl(Checker *c, const Node *n, Operator op) {
    const Item *item =
        require_lang(c->syntax, &c->checked->lang, op.lang, span_of(n), "this operator calls");
    return item ? method_of(item->value.trait, op.name) : NULL;
}

static Function *operator_method(Checker *c, const Node *n, Function *f, Type self, Type other) {
    if (!f || self.kind == UNKNOWN) {
        return NULL;
    }
    signature(c->checked, f);
    const size_t count = other.kind == UNKNOWN ? 1 : 2;
    if (f->generics.count != count || f->invalid_signature || !f->result.name) {
        return NULL;
    }
    Generics args = fresh_arguments(c->arena, f->generics);
    args.args[0].type = self;
    if (count == 2) {
        args.args[1].type = other;
    }
    // By now the operand after it has stated what it can. What is still open is held to its bounds
    // at the end of the body, where a later line has.
    args = substitute_arguments(c->arena, (Generics){0}, args);
    if (!open_argument(args.args[0]) && !check_bounds(c, n, f, args)) {
        abandon_inference(other);
        if (f->result.kind != TYPE_PARAM || !type_parameter(f->result)->projection) {
            return NULL;
        }
        return function_instance(c->arena, f, args);
    }
    Function *call = function_instance(c->arena, f, args);
    (void)resolve_method(c->arena, call);
    return call;
}

bool text_equality(Checker *c, const Node *n) {
    if (!c->checked->text_eq) {
        const Item *item =
            require_lang(c->syntax, &c->checked->lang, LI_EQ, span_of(n), "a text is matched by");
        if (item) {
            Function *eq = method_of(item->value.trait, operator_of(V_EQ).name);
            c->checked->text_eq = operator_method(c, n, eq, primitive("Str"), unknown_type());
        }
    }
    return c->checked->text_eq != NULL;
}

static Expr *call_expr(Checker *c, const Node *n, Function *method, Expr *values) {
    Expr *call = make_expr(c, n, CALL, method ? method->result : unknown_type(), values);
    call->value.callee = method;
    if (!method) {
        c->function->invalid = true;
    }
    return call;
}

static bool range(Type type) {
    return is_lang(type, LI_RANGE) || is_lang(type, LI_RANGE_INCLUSIVE) ||
           is_lang(type, LI_RANGE_FROM);
}

typedef struct {
    Type type;
    bool candidate;
} OperandHint;

// What an impl states of the operand after `Self`, where it is one for `owner`: `open` where the
// owner leaves an argument of the impl to that operand.
typedef struct {
    Type type;
    bool fits, open;
} StatedOperand;

static StatedOperand stated_operand(Checker *c, const Implementation *impl, Type owner) {
    const Generics header = impl->header.args;
    Generics args = fresh_arguments(c->arena, impl->generics);
    infer(args, header.args[0].type, owner);
    if (!same_type(substitute(c->arena, args, header.args[0].type), owner)) {
        return (StatedOperand){0};
    }
    if (!inferred(args)) {
        return (StatedOperand){.type = unknown_type(), .fits = true, .open = true};
    }
    return (StatedOperand){.type = substitute(c->arena, args, header.args[1].type), .fits = true};
}

static const Trait *operand_trait(const Checker *c, Lang lang) {
    const Item *item = c->checked->lang.items[lang];
    return item && item->value.trait->generics.count == 2 ? item->value.trait : NULL;
}

static OperandHint rhs_hint(Checker *c, Lang lang, Type owner, const Node *at) {
    const Trait *trait = operand_trait(c, lang);
    OperandHint hint = {.type = unknown_type()};
    if (!trait) {
        return hint;
    }
    if (owner.kind == TYPE_PARAM) {
        for (const Bound *b = type_parameter(owner)->bounds; b; b = b->next) {
            if (b->trait == trait) {
                hint.candidate = true;
            }
        }
        return hint;
    }
    size_t found = 0;
    for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
        const StatedOperand stated = stated_operand(c, impl, owner);
        if (!stated.fits) {
            continue;
        }
        hint.candidate = true;
        if (lang == LI_INDEX && (at->kind == N_RANGE ? !is_lang(stated.type, range_kind(at))
                                 : index_list(at) ? !stated.open && stated.type.kind != ARRAY_TYPE
                                                  : at->kind == N_INT && range(stated.type))) {
            continue;
        }
        hint.type = found++ ? unknown_type() : stated.type;
    }
    return hint;
}

// Where several impls take an operand and `value` could be of one alone, it is of that: `v -
// Vec3.X` of a `Sub<Vec3>`, as no `Sub<T>` with a `T: Part` beside it takes a vector.
static void settle_operand(Checker *c, Lang lang, Type owner, Expr *value) {
    const Trait *trait = operand_trait(c, lang);
    if (!trait || owner.kind == TYPE_PARAM || value->type.kind == UNKNOWN) {
        return;
    }
    const Type found = resolve_type(c->arena, value->type);
    Type only = unknown_type();
    for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
        const StatedOperand stated = stated_operand(c, impl, owner);
        if (!stated.fits || shut_out(c->arena, impl, 1, found) ||
            (!stated.open && !could_be(stated.type, value->type))) {
            continue;
        }
        if (stated.open || only.kind != UNKNOWN) {
            return;
        }
        only = stated.type;
    }
    if (only.kind != UNKNOWN) {
        (void)equate(c->arena, only, value->type);
    }
}

// Whether `type` is a number's with no type yet, or a range's or an array's of one.
static bool awaits_number(Type type) {
    return unbound_number(type) || (type.kind == ARRAY_TYPE && unbound_number(*element_of(type))) ||
           (range(type) && unbound_number(named_record(type)->generics.args[0].type));
}
// Only an impossible receiver rules out the operator before a number has a type.
static Type operand_type(Arena *arena, Type owner, const Expr *value, OperandHint hint) {
    const Type type = resolve_type(arena, value->type);
    return hint.candidate && !owner.open && awaits_number(type) ? unknown_type() : type;
}

static Expr *check_index(Checker *c, const Node *n, const Node *indices, Expect expect) {
    return indices ? hold_to(c, n, array_literal(c, n, indices, expect), expect)
                   : check_as(c, n, expect);
}
// The same in a `gpu fn`: the place behind the pointer that `GpuIndex.place(base, index)` gives.
static Expr *gpu_index(Checker *c, const Node *n, Expr *base, const Node *index) {
    const Type owner = base->type;
    if (!known_for(c, owner, LI_GPU_INDEX, base->node)) {
        return make_expr(c, n, INDEX, unknown_type(), base);
    }
    Function *decl = operator_decl(c, n, (Operator){.lang = LI_GPU_INDEX, .name = "place"});
    Expr *value = check_expr(c, index, index_type(c));
    if (!decl) {
        return make_expr(c, n, DEREF, unknown_type(), call_expr(c, n, NULL, NULL));
    }
    Expr *given_base = given(c, base, owner, GIVEN);
    given_base->next = value;
    Expr *call = call_expr(c, n, operator_method(c, n, decl, owner, unknown_type()), given_base);
    const Type found = resolve_type(c->arena, call->type);
    if (found.kind == UNKNOWN) {
        return make_expr(c, n, DEREF, unknown_type(), call);
    }
    if (!pointer(found)) {
        check_error(
            c, n, COMBINE(c->arena, "this operator does not take ", type_phrase(c->arena, found)));
        return wrong_expr(c, n, NULL);
    }
    return make_expr(c, n, DEREF, *element_of(found), call);
}
Expr *index_trait(Checker *c, const Node *n, Expr *base, const Node *index) {
    if (stage_here(c) == V_GPU) {
        return gpu_index(c, n, base, index);
    }
    const Type owner = base->type;
    if (!known_for(c, owner, LI_INDEX, base->node)) {
        return make_expr(c, n, INDEX, unknown_type(), base);
    }
    Function *decl = operator_decl(c, n, (Operator){.lang = LI_INDEX, .name = "index"});
    if (!decl) {
        // An open range and a list only have a meaning once the index operation is known.
        if (index->kind != N_RANGE && !unnamed_list(index)) {
            check_aside(c, index, expects(unknown_type(), PLACE));
        }
        return call_expr(c, n, NULL, NULL);
    }
    Expr *place = borrow(c, base->node, base, SHARED_REF);
    const OperandHint hint = rhs_hint(c, LI_INDEX, owner, index);
    const Node *indices = indices_of(c, index);
    Expr *value = check_index(c, index, indices, expects(hint.type, PLACE));
    settle_operand(c, LI_INDEX, owner, value);
    const Type found = resolve_type(c->arena, value->type);
    if (indices && found.kind == ARRAY_TYPE && unbound_number(*element_of(found))) {
        // Numbers that nothing else gives a type are what those of an array are.
        (void)equate(c->arena, primitive("usize"), *element_of(found));
    }
    const Type other = operand_type(c->arena, owner, value, hint);
    place->next = given(c, value, other, GIVEN);
    Function *method = operator_method(c, n, decl, owner, other);
    Expr *call = call_expr(c, n, method, place);
    return deref(c, n, call);
}

Expr *mutable_index(Checker *c, Expr *call) {
    if (call->kind != CALL || call->node->kind != N_INDEX) {
        return NULL;
    }
    Expr *lent = call->first;
    const Function *shared = call->value.callee;
    // What it calls is not known before the number has a type, and what it lends is.
    const Node *index = child(call->node, R_INDEX);
    const bool awaits = !shared && lent && lent->kind == BORROW && lent->next &&
                        awaits_number(resolve_type(c->arena, lent->next->type)) &&
                        rhs_hint(c, LI_INDEX, lent->first->type, index).candidate;
    if (!awaits && (!shared || !shared->trait || shared->trait->lang != LI_INDEX)) {
        return NULL;
    }
    // What a wrong type is lent of is told of there alone.
    if (!awaits && call->type.kind == UNKNOWN) {
        return NULL;
    }
    assert(lent->kind == BORROW);
    Expr *base = lent->first;
    Function *decl =
        operator_decl(c, call->node, (Operator){.lang = LI_INDEX_MUT, .name = "index_mut"});
    const OperandHint hint =
        awaits ? rhs_hint(c, LI_INDEX_MUT, base->type, index) : (OperandHint){0};
    const Type other =
        awaits ? operand_type(c->arena, base->type, lent->next, hint) : lent->next->type;
    Function *method = operator_method(c, call->node, decl, base->type, other);
    if (!method) {
        c->function->invalid = true;
    }
    lent->type = reference_to(c->arena, MUT_REF, base->type);
    lent->value.reserved = true;
    call->value.callee = method;
    call->lends_place = true;
    call->type = method ? method->result : unknown_type();
    return base;
}

Expr *viewed(Checker *c, Expr *e, Type want) {
    want = resolve_type(c->arena, want);
    const Type found = resolve_type(c->arena, e->type);
    if (!reference(want) || want.kind != found.kind) {
        return NULL;
    }
    const Type of = *element_of(found);
    if (of.kind == INFER_TYPE || of.kind == UNKNOWN || could_be(*element_of(want), of)) {
        return NULL;
    }
    const bool shared = found.kind == SHARED_REF;
    const Item *item = c->checked->lang.items[shared ? LI_VIEW : LI_VIEW_MUT];
    if (!item) {
        return NULL;
    }
    const Bound goal = goal_for(c->arena, item->value.trait, of);
    if (!matching_impl(c->arena, &goal).impl && select_impl(c->arena, &goal).kind != ASSUMED) {
        return NULL;
    }
    Function *decl = method_of(item->value.trait, shared ? "view" : "view_mut");
    Function *method = operator_method(c, e->node, decl, of, unknown_type());
    return method && could_be(want, method->result) ? call_expr(c, e->node, method, e) : NULL;
}

Expr *unary_trait(Checker *c, const Node *n, Expr *arg) {
    const Type type = arg->type;
    const Operator op = called_on(c, tag_of(n, R_OP), type);
    if (!known_for(c, type, op.lang, required(n, R_OPERAND))) {
        return make_expr(c, n, CALL, unknown_type(), arg);
    }
    Expr *value = given(c, arg, type, GIVEN);
    Function *method = operator_method(c, n, operator_decl(c, n, op), type, unknown_type());
    return call_expr(c, n, method, value);
}

// What the operator `tag` gives, whose function gives `result`: a comparison and an assignment give
// the same where the type has none.
static Type whatever_operands(Tag tag, Type result) {
    const Lang lang = operator_of(tag).lang;
    return lang == LI_EQ || lang == LI_ORD ? primitive("bool")
           : tag > V_ASSIGN                ? unit_type()
                                           : result;
}

// The call of `decl`, the operator's function: `right` is an operand of the type `other`, or one of
// `left`'s type where it is compared.
static Expr *operator_call(Checker *c, const Node *n, Function *decl, Expr *left, Expr *right,
                           Type other) {
    const Tag tag = tag_of(n, R_OP);
    const Operator op = operator_of(tag);
    const Type type = left->type;
    const Node *rhs = required(n, R_RHS);
    // Of an operand that is wrong nothing states what the other, not known yet, is.
    if (left->type.open && right->type.kind == UNKNOWN) {
        left->next = right;
        Expr *failed = call_expr(c, n, NULL, left);
        failed->type = whatever_operands(tag, failed->type);
        return failed;
    }
    if (op.lang == LI_EQ || op.lang == LI_ORD) {
        left = borrow(c, left->node, left, SHARED_REF);
        right = borrow(c, right->node, right, SHARED_REF);
        // A `Never` stands for any value, and a reference to one for no other reference.
        if (right->type.kind == SHARED_REF && element_of(right->type)->kind == NEVER) {
            (void)require_type(c, rhs, left->type, right->type);
        }
    } else {
        if (tag > V_ASSIGN) {
            left = borrow(c, left->node, left, MUT_REF);
            left->value.reserved = true;
        } else {
            left = given(c, left, type, GIVEN);
        }
        right = given(c, right, other, GIVEN);
    }
    left->next = right;
    Function *method = operator_method(c, n, decl, type, other);
    Expr *call = call_expr(c, n, method, left);
    if (!method && type.kind != UNKNOWN && other.kind == UNKNOWN && decl->generics.count == 2) {
        // What it gives is known by name: the type of the impl for the number, once it has one.
        Generics args = fresh_arguments(c->arena, decl->generics);
        args.args[0].type = type;
        args.args[1].type = right->type;
        call->type = substitute(c->arena, args, decl->result);
    }
    call->type = whatever_operands(tag, call->type);
    return call;
}
Expr *binary_trait(Checker *c, const Node *n, Expr *left) {
    const Type type = left->type;
    const Operator op = called_on(c, tag_of(n, R_OP), type);
    const Node *rhs = required(n, R_RHS);
    if (!known_for(c, type, op.lang, required(n, R_LHS))) {
        return make_expr(c, n, CALL, whatever_operands(tag_of(n, R_OP), unknown_type()), left);
    }
    if (!op.name) {
        check_error(c, left->node,
                    COMBINE(c->arena, "this operator does not take `", type.name, "`"));
        left->next = check_as(c, rhs, expects(unknown_type(), PLACE));
        return make_expr(c, n, CALL, unknown_type(), left);
    }
    Function *decl = operator_decl(c, n, op);
    if (!decl) {
        left->next = check_as(c, rhs, expects(unknown_type(), PLACE));
        return call_expr(c, n, NULL, left);
    }
    const bool compare = op.lang == LI_EQ || op.lang == LI_ORD;
    const OperandHint hint =
        compare ? (OperandHint){.type = type} : rhs_hint(c, op.lang, type, rhs);
    Expr *right = check_as(c, rhs, expects(hint.type, PLACE));
    if (!compare) {
        settle_operand(c, op.lang, type, right);
    }
    if (!compare && holds_error(type, 0)) {
        // Of an operand that is wrong nothing states what the other, not known yet, is.
        abandon_inference(right->type);
    }
    const Type other = compare ? unknown_type() : operand_type(c->arena, type, right, hint);
    return operator_call(c, n, decl, left, right, other);
}
Expr *mixed_call(Checker *c, const Node *n, Expr *left, Expr *right) {
    Function *decl = operator_decl(c, n, called_on(c, tag_of(n, R_OP), right->type));
    // It is mixed by an impl of the operator's trait.
    assert(decl);
    return operator_call(c, n, decl, left, right, right->type);
}
bool mixed_operator(Checker *c, Tag tag, Type left, Type right) {
    if ((left.kind != SIGNED && left.kind != UNSIGNED && left.kind != FLOAT) ||
        builtin_operand(right)) {
        return false;
    }
    const Item *item = c->checked->lang.items[called_on(c, tag, right).lang];
    if (!item || item->value.trait->generics.count != 2) {
        return false;
    }
    Trait *trait = item->value.trait;
    Bound goal = {.trait = trait, .args = fresh_arguments(c->arena, trait->generics)};
    goal.args.args[0].type = left;
    goal.args.args[1].type = right;
    return select_impl(c->arena, &goal).kind == IMPLEMENTED;
}
