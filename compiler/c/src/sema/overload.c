#include "inference.h"
#include "instance.h"
#include "lower.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

static const Type unknown = {.name = "?"};

typedef struct {
    Lang lang;
    const char *name;
} Operator;

static const Operator operators[V_SHR_ASSIGN + 1] = {
    [V_ADD] = {LI_ADD, "add"},
    [V_SUB] = {LI_SUB, "sub"},
    [V_MUL] = {LI_MUL, "mul"},
    [V_DIV] = {LI_DIV, "div"},
    [V_REM] = {LI_REM, "rem"},
    [V_NEG] = {LI_NEG, "neg"},
    [V_BIT_AND] = {LI_BIT_AND, "bit_and"},
    [V_BIT_OR] = {LI_BIT_OR, "bit_or"},
    [V_BIT_XOR] = {LI_BIT_XOR, "bit_xor"},
    [V_SHL] = {LI_SHL, "shl"},
    [V_SHR] = {LI_SHR, "shr"},
    [V_NOT] = {LI_NOT, "not"},
    [V_BIT_AND_ASSIGN] = {LI_BIT_AND_ASSIGN, "bit_and_assign"},
    [V_BIT_OR_ASSIGN] = {LI_BIT_OR_ASSIGN, "bit_or_assign"},
    [V_BIT_XOR_ASSIGN] = {LI_BIT_XOR_ASSIGN, "bit_xor_assign"},
    [V_SHL_ASSIGN] = {LI_SHL_ASSIGN, "shl_assign"},
    [V_SHR_ASSIGN] = {LI_SHR_ASSIGN, "shr_assign"},
    [V_ADD_ASSIGN] = {LI_ADD_ASSIGN, "add_assign"},
    [V_SUB_ASSIGN] = {LI_SUB_ASSIGN, "sub_assign"},
    [V_MUL_ASSIGN] = {LI_MUL_ASSIGN, "mul_assign"},
    [V_DIV_ASSIGN] = {LI_DIV_ASSIGN, "div_assign"},
    [V_REM_ASSIGN] = {LI_REM_ASSIGN, "rem_assign"},
    [V_EQ] = {LI_EQ, "eq"},
    [V_NE] = {LI_EQ, "ne"},
    [V_LT] = {LI_ORD, "lt"},
    [V_GT] = {LI_ORD, "gt"},
    [V_LE] = {LI_ORD, "le"},
    [V_GE] = {LI_ORD, "ge"}};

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
    if (f->generics.count != count || f->invalid || !f->result.name) {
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
    if (!argument_variable(args.args[0]) && !check_bounds(c, n, f, args)) {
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

void text_equality(Checker *c, const Node *n) {
    if (!c->checked->text_eq) {
        const Item *item =
            require_lang(c->syntax, &c->checked->lang, LI_EQ, span_of(n), "a text is matched by");
        if (item) {
            Function *eq = method_of(item->value.trait, operators[V_EQ].name);
            c->checked->text_eq = operator_method(c, n, eq, primitive("Str"), unknown);
        }
    }
    if (!c->checked->text_eq) {
        c->function->invalid = true;
    }
}

static Expr *call_expr(Checker *c, const Node *n, Function *method, Expr *values) {
    Expr *call = make_expr(c, n, CALL, method ? method->result : unknown, values);
    call->value.callee = method;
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
        return (StatedOperand){.type = unknown, .fits = true, .open = true};
    }
    return (StatedOperand){.type = substitute(c->arena, args, header.args[1].type), .fits = true};
}

static const Trait *operand_trait(const Checker *c, Lang lang) {
    const Item *item = c->checked->lang.items[lang];
    return item && item->value.trait->generics.count == 2 ? item->value.trait : NULL;
}

static OperandHint rhs_hint(Checker *c, Lang lang, Type owner, const Node *at) {
    const Trait *trait = operand_trait(c, lang);
    OperandHint hint = {.type = unknown};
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
                                                     : at->kind == N_INT && range(stated.type))) {
            continue;
        }
        hint.type = found++ ? unknown : stated.type;
    }
    return hint;
}

// Where several impls take an operand and `value` could be of one alone, it is of that.
static void settle_operand(Checker *c, Lang lang, Type owner, Expr *value) {
    const Trait *trait = operand_trait(c, lang);
    if (!trait || owner.kind == TYPE_PARAM || value->type.kind == UNKNOWN) {
        return;
    }
    Type only = unknown;
    for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
        const StatedOperand stated = stated_operand(c, impl, owner);
        if (!stated.fits || (!stated.open && !could_be(stated.type, value->type))) {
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

// Only an impossible receiver rules out the operator before a number has a type.
static Type operand_type(Arena *arena, const Expr *value, OperandHint hint) {
    const Type type = resolve_type(arena, value->type);
    if (hint.candidate &&
        (unbound_number(type) ||
         (range(type) && unbound_number(named_record(type)->generics.args[0].type)))) {
        return unknown;
    }
    return type;
}

Expr *index_trait(Checker *c, const Node *n, Expr *base, const Node *index) {
    const Type owner = base->type;
    if (!known_for(c, owner, LI_INDEX, base->node)) {
        return make_expr(c, n, INDEX, unknown, base);
    }
    Function *decl = operator_decl(c, n, (Operator){LI_INDEX, "index"});
    if (!decl) {
        // An open range only has a meaning once the index operation is known.
        if (index->kind != N_RANGE) {
            (void)check_as(c, index, unknown, PLACE);
        }
        return call_expr(c, n, NULL, NULL);
    }
    Expr *place = borrow(c, base->node, base, SHARED_REF);
    const OperandHint hint = rhs_hint(c, LI_INDEX, owner, index);
    const bool outer = c->invalid_hint;
    c->invalid_hint = false;
    Expr *value = check_as(c, index, hint.type, PLACE);
    c->invalid_hint = outer;
    settle_operand(c, LI_INDEX, owner, value);
    const Type other = operand_type(c->arena, value, hint);
    place->next = given(c, value, other, GIVEN);
    Function *method = operator_method(c, n, decl, owner, other);
    Expr *call = call_expr(c, n, method, place);
    return deref(c, n, call);
}

Expr *mutable_index(Checker *c, Expr *call) {
    if (call->kind != CALL || call->node->kind != N_BRACKET || !call->value.callee ||
        !call->value.callee->trait || call->value.callee->trait->lang != LI_INDEX) {
        return NULL;
    }
    Expr *lent = call->first;
    assert(lent->kind == BORROW);
    Expr *base = lent->first;
    Function *decl = operator_decl(c, call->node, (Operator){LI_INDEX_MUT, "index_mut"});
    Function *method = operator_method(c, call->node, decl, base->type, lent->next->type);
    if (!method) {
        c->function->invalid = true;
    }
    lent->type = reference_to(c->arena, MUT_REF, base->type);
    lent->value.reserved = true;
    call->value.callee = method;
    call->type = method ? method->result : unknown;
    return base;
}

Expr *unary_trait(Checker *c, const Node *n, Expr *arg) {
    const Type type = arg->type;
    const Operator op = operators[tag_of(n, R_OP)];
    if (!known_for(c, type, op.lang, arg->node)) {
        return make_expr(c, n, CALL, unknown, arg);
    }
    Expr *value = given(c, arg, type, GIVEN);
    Function *method = operator_method(c, n, operator_decl(c, n, op), type, unknown);
    return call_expr(c, n, method, value);
}

// `right` is an operand of the type `other`, or one of `left`'s type where it is compared.
static Expr *operator_call(Checker *c, const Node *n, Expr *left, Expr *right, Type other) {
    const Tag tag = tag_of(n, R_OP);
    const Operator op = operators[tag];
    const Type type = left->type;
    const Node *rhs = required(n, R_RHS);
    Function *decl = operator_decl(c, n, op);
    // Of an operand that is wrong nothing states what the other, not known yet, is.
    if (!decl || (left->type.variable && right->type.kind == UNKNOWN)) {
        left->next = right;
        return call_expr(c, n, NULL, left);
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
    return call_expr(c, n, method, left);
}
Expr *binary_trait(Checker *c, const Node *n, Expr *left) {
    const Operator op = operators[tag_of(n, R_OP)];
    const Type type = left->type;
    const Node *rhs = required(n, R_RHS);
    if (!known_for(c, type, op.lang, left->node)) {
        return make_expr(c, n, CALL, unknown, left);
    }
    if (!op.name) {
        check_error(c, left->node,
                    combine(c->arena, "this operator does not take `", type.name, "`"));
        (void)check_as(c, rhs, unknown, PLACE);
        return make_expr(c, n, CALL, unknown, NULL);
    }
    const bool compare = op.lang == LI_EQ || op.lang == LI_ORD;
    const OperandHint hint =
        compare ? (OperandHint){.type = type} : rhs_hint(c, op.lang, type, rhs);
    Expr *right = check_as(c, rhs, hint.type, PLACE);
    if (!compare) {
        settle_operand(c, op.lang, type, right);
    }
    const Type other = compare ? unknown : operand_type(c->arena, right, hint);
    return operator_call(c, n, left, right, other);
}
Expr *mixed_call(Checker *c, const Node *n, Expr *left, Expr *right) {
    return operator_call(c, n, left, right, right->type);
}
bool mixed_operator(Checker *c, Tag tag, Type left, Type right) {
    if ((left.kind != SIGNED && left.kind != UNSIGNED && left.kind != FLOAT) ||
        builtin_operand(right)) {
        return false;
    }
    const Operator op = operators[tag];
    const Item *item = c->checked->lang.items[op.lang];
    if (!item || item->value.trait->generics.count != 2) {
        return false;
    }
    Trait *trait = item->value.trait;
    Bound goal = {.trait = trait, .args = fresh_arguments(c->arena, trait->generics)};
    goal.args.args[0].type = left;
    goal.args.args[1].type = right;
    return select_impl(c->arena, &goal).kind == IMPLEMENTED;
}
static BasicBlock *assign_operator(Builder *b, Instruction value, BasicBlock *next) {
    BasicBlock *start = fresh(b);
    place(b, start);
    emit(b, value);
    jump(b, next);
    return start;
}

static BasicBlock *ordering(Builder *b, const Instruction *call, Operand left, Operand right) {
    const Type result = call->data.call->callee->result;
    assert(result.kind == ENUM_TYPE);
    assert(record_of(result)->variant_count == 3);
    BasicBlock *outcomes[3];
    for (size_t i = 0; i < 3; ++i) {
        Expr *variant = NEW(b->arena, Expr, 1);
        *variant = (Expr){.kind = VARIANT,
                          .type = result,
                          .node = call->at->node,
                          .value.variant = &record_of(result)->variants[i]};
        outcomes[i] = assign_operator(
            b, (Instruction){.kind = ASSEMBLE, .at = variant, .dest = call->dest}, call->target);
    }
    const Type boolean = primitive("bool");
    BasicBlock *otherwise = outcomes[2];
    for (size_t i = 2; i > 0; --i) {
        const size_t slot = add_local(b->arena, b->mir, boolean, NULL);
        BasicBlock *test = fresh(b);
        place(b, test);
        emit(b, (Instruction){.kind = CALCULATE,
                              .op = i == 1 ? V_LT : V_EQ,
                              .at = call->at,
                              .args = (Operand[2]){left, right},
                              .dest = slot});
        emit(b, (Instruction){.kind = SWITCH,
                              .args = (Operand[1]){{.slot = slot, .type = boolean}},
                              .target = outcomes[i - 1],
                              .data.branch = &(Branch){.value = 1, .other = otherwise}});
        otherwise = test;
    }
    return otherwise;
}

bool lower_operator(Checked *checked, Mir *mir, Instruction *call) {
    const Function *f = call->data.call->callee;
    if (!f->origin || !f->impl_count) {
        return false;
    }
    const Lang lang = f->trait->lang;
    if (lang != LI_INTO_ITERATOR && lang != LI_SHOW && (lang < LI_ADD || lang > LI_ORD)) {
        return false;
    }
    Bound goal = {.trait = f->trait, .args = f->generics};
    goal.args.count = f->impl_count;
    Arena *arena = checked->program->arena;
    if (select_impl(arena, &goal).kind != BUILT_IN) {
        return false;
    }
    if (lang == LI_SHOW) {
        return lower_show(checked, mir, call);
    }
    const Text name = spelling(f->module->syntax, token_of(f->node, R_NAME));
    Builder builder = {.arena = arena, .mir = mir, .checked = checked};
    if (lang == LI_INTO_ITERATOR) {
        if (call->data.call->arity != 1 || !equals(name, "into_iter")) {
            return false;
        }
        const Instruction value = {
            .kind = COPY, .at = call->at, .dest = call->dest, .args = (Operand[1]){call->args[0]}};
        BasicBlock *first = assign_operator(&builder, value, call->target);
        *call = (Instruction){.kind = GOTO, .target = first};
        return true;
    }
    const bool cmp = lang == LI_ORD && equals(name, "cmp");
    Tag tag = V_PRIVATE;
    for (Tag op = V_NEG; op <= V_SHR_ASSIGN; op++) {
        if (operators[op].lang == lang && equals(name, operators[op].name)) {
            tag = op;
            break;
        }
    }
    const bool unary = tag == V_NEG || tag == V_NOT;
    if ((!cmp && tag == V_PRIVATE) || call->data.call->arity != (unary ? 1U : 2U)) {
        return false;
    }
    Operand operands[2] = {call->args[0]};
    Instruction value = {
        .kind = CALCULATE, .at = call->at, .op = tag, .dest = call->dest, .args = operands};
    if (!unary) {
        operands[1] = call->args[1];
    }
    if (lang == LI_EQ || lang == LI_ORD) {
        operands[0] = pointed_to(arena, operands[0]);
        operands[1] = pointed_to(arena, operands[1]);
    } else if (tag > V_ASSIGN) {
        operands[0] = pointed_to(arena, operands[0]);
        value.dest = operands[0].slot;
        value.field = operands[0].field;
        value.op = assignment_op(tag);
    }
    BasicBlock *first = cmp ? ordering(&builder, call, operands[0], operands[1])
                            : assign_operator(&builder, value, call->target);
    *call = (Instruction){.kind = GOTO, .target = first};
    return true;
}
// A built-in reached through a trait object needs an entry in its table.
void operator_method_body(Checked *checked, Function *f) {
    Bound goal = {.trait = f->trait, .args = f->generics};
    goal.args.count = f->impl_count;
    Arena *arena = checked->program->arena;
    if (!f->impl_count || select_impl(arena, &goal).kind != BUILT_IN) {
        return;
    }
    Mir *mir = NEW(arena, Mir, 1);
    *mir = (Mir){0};
    Builder b = {.arena = arena, .mir = mir, .checked = checked, .function = f};
    add_local(arena, mir, f->result, NULL);
    Operand *args = NEW(arena, Operand, f->arity);
    for (size_t j = 0; j < f->arity; j++) {
        Type type = f->params[j].type;
        args[j] = (Operand){
            .type = type, .slot = add_local(arena, mir, type, NULL), .moving = !copyable(type)};
    }
    Expr *op = NEW(arena, Expr, 1);
    *op = (Expr){.kind = CALL, .node = f->node, .type = f->result, .value.callee = f};
    BasicBlock *start = fresh(&b), *done = fresh(&b);
    place(&b, start);
    Instruction *call =
        emit(&b, (Instruction){.kind = INVOKE,
                               .at = op,
                               .dest = 0,
                               .args = args,
                               .target = done,
                               .data.call = &(Invocation){.callee = f, .arity = f->arity}});
    place(&b, done);
    emit(&b, (Instruction){.kind = RET});
    if (lower_operator(checked, mir, call)) {
        // A built-in has MIR in place of the trait's default body, even when that body reflects.
        f->reflecting = false;
        f->body = op;
        f->mir = mir;
        finish_body(checked, f);
    }
}
