#include "inference.h"
#include "callable.h"
#include "comptime.h"
#include "dynamic.h"
#include "instance.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

enum { INFERENCE_LIMIT = 256 };
struct Variable {
    Type assigned;
    Argument value;
    const Node *site;
    const char *name;
    Variable *next;
};

Variable *open_argument(Generics args) {
    for (size_t i = 0; i < args.count; i++) {
        const Parameter *symbol = args.args[i].symbol;
        if (symbol && symbol->inferred) {
            return symbol->inferred;
        }
        if (args.args[i].type.variable) {
            return args.args[i].type.variable;
        }
    }
    return NULL;
}
static Variable *new_variable(Checker *c, const Node *n, const char *name) {
    Function *owner = c->function->enclosing ? c->function->enclosing : c->function;
    Variable *v = NEW(c->arena, Variable, 1);
    *v = (Variable){.site = n, .name = name, .next = owner->variables};
    owner->variables = v;
    return v;
}
Type number_variable(Checker *c, const Node *n, Type type) {
    type.variable = new_variable(c, n, NULL);
    return type;
}
bool infer_missing(Checker *c, const Node *n, Generics args) {
    if (!c->function) {
        return complete_arguments(c, n, args);
    }
    // Variables are pushed at the head. Report free arguments in declaration order.
    for (size_t i = args.count; i-- > 0;) {
        if (args.args[i].type.kind != UNKNOWN) {
            continue;
        }
        Parameter *p = args.params[i];
        if (p->node->kind == N_VALUE_PARAM && p->invalid_bound) {
            return false;
        }
        Variable *v = new_variable(c, n, p->name);
        if (p->node->kind == N_VALUE_PARAM) {
            Parameter *placeholder = NEW(c->arena, Parameter, 1);
            *placeholder = (Parameter){
                .name = "_", .node = p->node, .value_type = p->value_type, .inferred = v};
            args.args[i] = (Argument){.type = p->value_type, .symbol = placeholder};
        } else {
            args.args[i].type = (Type){.kind = INFER_TYPE, .name = "_", .variable = v};
        }
    }
    return true;
}
Argument resolve_value(Argument arg) {
    while (arg.symbol && arg.symbol->inferred && arg.symbol->inferred->value.type.kind != UNKNOWN) {
        arg = arg.symbol->inferred->value;
    }
    return arg;
}
typedef enum { COMPATIBLE, ASSIGN_TYPES, MATCH_WRITTEN } Unification;
static bool same_value(Argument a, Argument b, Unification mode) {
    a = resolve_value(a);
    b = resolve_value(b);
    if (a.symbol == b.symbol && a.bits == b.bits) {
        return true;
    }
    if (a.symbol && a.symbol->inferred) {
        if (mode == ASSIGN_TYPES) {
            a.symbol->inferred->value = b;
        }
        return true;
    }
    if (b.symbol && b.symbol->inferred) {
        if (mode == ASSIGN_TYPES) {
            b.symbol->inferred->value = a;
        }
        return true;
    }
    return false;
}
static Type root(Type type) {
    while (type.kind == INFER_TYPE || unbound_number(type)) {
        assert(type.variable);
        if (!type.variable->assigned.name) {
            break;
        }
        type = type.variable->assigned;
    }
    return type;
}
Type resolve_type(Arena *arena, Type type) {
    type = root(type);
    if (!type.variable || type.kind == INFER_TYPE || unbound_number(type)) {
        return type;
    }
    return substitute(arena, (Generics){0}, type);
}
static Generics variable_arguments(Type type) {
    if (type.kind == TYPE_PARAM) {
        return projection_goal(parameter_if_any(type))->args;
    }
    return bound_if_any(type) ? object_bound(type)->args : record_of(type)->generics;
}
static bool contains(Type type, const Variable *needle, size_t depth) {
    type = root(type);
    if (!type.variable) {
        return false;
    }
    if (type.kind == INFER_TYPE || unbound_number(type)) {
        return type.variable == needle;
    }
    if (depth >= INFERENCE_LIMIT) {
        return true;
    }
    if (element_if_any(type)) {
        return contains(*element_of(type), needle, depth + 1);
    }
    if (type.kind == FUNCTION_TYPE) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; i++) {
            if (contains(f->params[i].type, needle, depth + 1)) {
                return true;
            }
        }
        return contains(f->result, needle, depth + 1);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record_of(type)->count; i++) {
            if (contains(record_of(type)->members[i].type, needle, depth + 1)) {
                return true;
            }
        }
        return false;
    }
    const Generics g = variable_arguments(type);
    for (size_t i = 0; i < g.count; i++) {
        if (contains(g.args[i].type, needle, depth + 1)) {
            return true;
        }
    }
    return false;
}
static bool unify(Type a, Type b, size_t depth, Unification mode) {
    if (depth >= INFERENCE_LIMIT) {
        return false;
    }
    a = root(a);
    b = root(b);
    if ((mode != MATCH_WRITTEN && (a.kind == UNKNOWN || b.kind == UNKNOWN)) || same_type(a, b)) {
        return true;
    }
    if (a.kind == INFER_TYPE || b.kind == INFER_TYPE) {
        Variable *v = a.kind == INFER_TYPE ? a.variable : b.variable;
        Type value = a.kind == INFER_TYPE ? b : a;
        if (mode != ASSIGN_TYPES) {
            return true;
        }
        if (contains(value, v, depth)) {
            return false;
        }
        v->assigned = value;
        return true;
    }
    if (unbound_number(a) || unbound_number(b)) {
        const Type number = unbound_number(a) ? a : b;
        const Type other = unbound_number(a) ? b : a;
        if (other.kind != number.kind &&
            (number.kind == UNBOUND_FLOAT ? other.kind != FLOAT
                                          : other.kind != SIGNED && other.kind != UNSIGNED)) {
            return false;
        }
        if (mode == ASSIGN_TYPES) {
            number.variable->assigned = other;
        }
        return true;
    }
    if (a.kind != b.kind || a.threads != b.threads ||
        (mode != MATCH_WRITTEN && !a.variable && !b.variable)) {
        return false;
    }
    if (element_if_any(a)) {
        if (!unify(*element_of(a), *element_of(b), depth + 1, mode)) {
            return false;
        }
        return a.kind != ARRAY_TYPE || same_value((Argument){.type = primitive("usize"),
                                                             .bits = array_length(a),
                                                             .symbol = parameter_if_any(a)},
                                                  (Argument){.type = primitive("usize"),
                                                             .bits = array_length(b),
                                                             .symbol = parameter_if_any(b)},
                                                  mode);
    }
    if (a.kind == FUNCTION_TYPE) {
        const Function *x = signature_of(a), *y = signature_of(b);
        if (x->arity != y->arity || x->effects.passed != y->effects.passed) {
            return false;
        }
        for (size_t i = 0; i < x->arity; i++) {
            if (x->params[i].source != y->params[i].source ||
                x->params[i].effect != y->params[i].effect ||
                !unify(x->params[i].type, y->params[i].type, depth + 1, mode)) {
                return false;
            }
        }
        return unify(x->result, y->result, depth + 1, mode);
    }
    if (a.kind == TUPLE_TYPE) {
        if (record_of(a)->count != record_of(b)->count) {
            return false;
        }
        for (size_t i = 0; i < record_of(a)->count; i++) {
            const Member *x = &record_of(a)->members[i], *y = &record_of(b)->members[i];
            if (strcmp(x->name, y->name) != 0 || !unify(x->type, y->type, depth + 1, mode)) {
                return false;
            }
        }
        return true;
    }
    if (bound_if_any(a)
            ? !bound_if_any(b) || object_bound(a)->trait != object_bound(b)->trait
            : !record_if_any(a) || !record_if_any(b) || record_of(a)->item != record_of(b)->item) {
        return false;
    }
    const Generics x = bound_if_any(a) ? object_bound(a)->args : record_of(a)->generics;
    const Generics y = bound_if_any(b) ? object_bound(b)->args : record_of(b)->generics;
    for (size_t i = 0; i < x.count; i++) {
        if (!same_value(x.args[i], y.args[i], mode) ||
            !unify(x.args[i].type, y.args[i].type, depth + 1, mode)) {
            return false;
        }
    }
    return true;
}
// An impl may spell out references that the trait puts into a `fn` through a type parameter.
bool written_alike(Type a, Type b) {
    return unify(a, b, 0, MATCH_WRITTEN);
}
bool could_be(Type expected, Type found) {
    return found.kind == NEVER || unify(expected, found, 0, COMPATIBLE);
}
bool equate(Type left, Type right) {
    return unify(left, right, 0, ASSIGN_TYPES);
}

void type_needed(Checker *c, Type type, const Node *at) {
    check_error(c, at, "nothing before this states its type: write it where the value is made");
    Variable *v = type.variable;
    if (v && !v->assigned.name && v->value.type.kind == UNKNOWN) {
        v->assigned = (Type){.name = "?"};
    }
}

bool known_for(Checker *c, Type type, Lang trait, const Node *at) {
    if (type.kind != TYPE_PARAM || !type.variable) {
        return true;
    }
    if (trait != LI_NONE) {
        for (const Bound *b = bounds_of(c, type); b; b = b->next) {
            if (b->trait->lang == trait) {
                return true;
            }
        }
    }
    type_needed(c, type, at);
    return false;
}

bool contains_projection(Type type) {
    if (type.kind == TYPE_PARAM) {
        return type_parameter(type)->projection != NULL;
    }
    if (element_if_any(type)) {
        return contains_projection(*element_of(type));
    }
    if (type.kind == FUNCTION_TYPE) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; ++i) {
            if (contains_projection(f->params[i].type)) {
                return true;
            }
        }
        return contains_projection(f->result);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record_of(type)->count; ++i) {
            if (contains_projection(record_of(type)->members[i].type)) {
                return true;
            }
        }
        return false;
    }
    if (record_if_any(type) || bound_if_any(type)) {
        Generics args = record_if_any(type) ? record_of(type)->generics : object_bound(type)->args;
        for (size_t i = bound_if_any(type) ? 1U : 0U; i < args.count; ++i) {
            if (contains_projection(args.args[i].type)) {
                return true;
            }
        }
    }
    return false;
}

bool unresolved_projection(Type type) {
    return type.variable && contains_projection(type);
}

// An associated type does not determine the arguments of its owner. Its
// bounds hold now, but a later line may select the impl and therefore its type.
typedef struct Obligation Obligation;
struct Obligation {
    const Node *node;
    Type want;
    union {
        Type found;
        Expr *value;
    } input;
    enum { TYPE_EQUALITY, VALUE_USE } kind;
    LateUse use;
    Obligation *next;
};

static void remember(Checker *c, Obligation value) {
    Obligation *pending = NEW(c->arena, Obligation, 1);
    value.next = c->function->obligations;
    *pending = value;
    c->function->obligations = pending;
}

void delay_use(Checker *c, LateUse use, Expr *value, Type want) {
    remember(c, (Obligation){.kind = VALUE_USE,
                             .node = value->node,
                             .input.value = value,
                             .want = want,
                             .use = use});
}
void delay_type(Checker *c, const Node *n, Type want, Type found) {
    remember(c, (Obligation){.kind = TYPE_EQUALITY, .node = n, .input.found = found, .want = want});
}

static void apply_use(Checker *c, const Obligation *pending, Type want) {
    Expr *slot = pending->input.value;
    slot->type = resolve_type(c->arena, slot->type);
    if (slot->type.variable || slot->type.kind == UNKNOWN) {
        return;
    }
    Expr *input = NEW(c->arena, Expr, 1);
    *input = *slot;
    input->next = NULL;
    input->label = NULL;
    Expr *result = pending->use == CAPTURE_VALUE ? capture_value(c, input)
                   : pending->use == WRAP_RESULT ? returned(c, input, want)
                   : pending->use == CONVERT_ERROR
                       ? convert_error(c, pending->node, want, input)
                       : given(c, input, want, pending->use == GIVE_VALUE ? GIVEN : RETURNED);
    if (pending->use == WRAP_RESULT) {
        require_type(c, pending->node, want, result->type);
    }
    result->next = slot->next;
    result->label = slot->label;
    *slot = *result;
}

static void obligations(Checker *c, Function *f) {
    Obligation *first = NULL;
    while (f->obligations) {
        Obligation *p = f->obligations;
        f->obligations = p->next;
        p->next = first;
        first = p;
    }
    Checker body = *c;
    body.function = f;
    for (const Obligation *p = first; p; p = p->next) {
        const Type want = resolve_type(c->arena, p->want);
        if (want.variable) {
            continue;
        }
        if (p->kind == TYPE_EQUALITY) {
            const Type actual = resolve_type(c->arena, p->input.found);
            if (!actual.variable) {
                require_type(&body, p->node, want, actual);
            }
        } else {
            apply_use(&body, p, want);
        }
    }
}

static void settle_expr(Checker *c, Expr *expr) {
    const bool pending = expr->kind == ERASE && (expr->type.variable || expr->first->type.variable);
    const bool number = expr->kind == LITERAL && unbound_number(expr->type);
    const bool inferred_fields =
        expr->type.variable && (expr->kind == STRUCT || expr->kind == VARIANT);
    Type type = resolve_type(c->arena, expr->type);
    expr->type = type;
    if (number && type.kind != UNKNOWN) {
        finish_number(c, expr);
    }
    if (inferred_fields && record_if_any(type) && record_of(type)->item) {
        require_bounds(c, expr->node, record_of(type)->generics);
    }
    if (expr->kind == CALL && expr->value.callee) {
        Function *callee = expr->value.callee;
        if (callee->origin && open_argument(callee->generics)) {
            Generics args = substitute_arguments(c->arena, (Generics){0}, callee->generics);
            (void)check_bounds(c, expr->node, callee->origin, args);
            callee = function_instance(c->arena, callee->origin, args);
            expr->value.callee = callee;
            expr->type = callee->result;
            if (callee->trait) {
                (void)resolve_method(c->arena, callee);
            }
        }
    } else if (expr->kind == GLOBAL && expr->named && expr->named->function->origin &&
               open_argument(expr->named->function->generics)) {
        Function *f = expr->named->function;
        Generics args = substitute_arguments(c->arena, (Generics){0}, f->generics);
        Expr *value = constant_instance(c, expr->node, f->origin, args);
        expr->kind = value->kind;
        expr->named = value->named;
        expr->type = value->type;
        expr->value = value->value;
    } else if (expr->kind == LET || expr->kind == BINDING || expr->kind == BOUND) {
        Binding *b = expr->value.binding;
        if (b) {
            b->type = resolve_type(c->arena, b->type);
        }
    } else if (expr->kind == VARIANT && record_if_any(type) && expr->value.variant) {
        expr->value.variant = &record_of(type)->variants[expr->value.variant->index];
    }
    for (Expr *item = expr->first; item; item = item->next) {
        settle_expr(c, item);
        if (item->label && record_if_any(type) && item->label->index < record_of(type)->count) {
            item->label = &record_of(type)->members[item->label->index];
        }
    }
    if (pending && reference(type) && element_of(type)->kind == DYN_TYPE &&
        reference(expr->first->type)) {
        if (!check_erasure(c, expr->node, *element_of(type), *element_of(expr->first->type))) {
            c->function->invalid = true;
        }
    }
    if (expr->kind == PROJECT && expr->first && record_if_any(expr->first->type) &&
        expr->value.member) {
        expr->value.member = &record_of(expr->first->type)->members[expr->value.member->index];
    }
    if (expr->kind == CALL_FN && expr->first) {
        Type base = expr->first->type;
        if (reference(base)) {
            base = *element_of(base);
        }
        if (base.kind == FUNCTION_TYPE) {
            expr->value.callee = signature_of(base);
        }
    }
}
static void abandon_value(const Parameter *p) {
    if (p && p->inferred) {
        const Argument arg = resolve_value((Argument){.symbol = p});
        if (arg.symbol && arg.symbol->inferred) {
            arg.symbol->inferred->assigned = (Type){.name = "?"};
        }
    }
}
static void abandon(Type type, size_t depth) {
    type = root(type);
    if (!type.variable) {
        return;
    }
    if (unbound_number(type) || type.kind == INFER_TYPE) {
        type.variable->assigned = (Type){.name = "?"};
        return;
    }
    if (depth >= INFERENCE_LIMIT) {
        return;
    }
    if (element_if_any(type)) {
        if (type.kind == ARRAY_TYPE) {
            abandon_value(parameter_if_any(type));
        }
        abandon(*element_of(type), depth + 1);
    } else if (type.kind == FUNCTION_TYPE) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; ++i) {
            abandon(f->params[i].type, depth + 1);
        }
        abandon(f->result, depth + 1);
    } else if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record_of(type)->count; ++i) {
            abandon(record_of(type)->members[i].type, depth + 1);
        }
    } else {
        const Generics g = variable_arguments(type);
        for (size_t i = 0; i < g.count; ++i) {
            abandon(g.args[i].type, depth + 1);
            abandon_value(g.args[i].symbol);
        }
    }
}
void abandon_inference(Type type) {
    abandon(type, 0);
}
void settle_numbers(Checker *c, const Variable *mark) {
    const Function *owner = c->function->enclosing ? c->function->enclosing : c->function;
    for (Variable *v = owner->variables; v != mark; v = v->next) {
        if (!v->name && !v->assigned.name) {
            diagnose(c->syntax,
                     (Problem){.span = span_of(v->site),
                               .after_inference = true,
                               .text = "a number needs a type here: a suffix, as `5_i32`, "
                                       "or a place that states one"});
            v->assigned = (Type){.name = "?"};
            c->function->invalid = true;
        }
    }
}
void settle_body(Checker *c) {
    Function *root_fn = c->function;
    if (!root_fn->variables) {
        check_coverage(c);
        return;
    }
    settle_numbers(c, NULL);
    bool solved = true;
    for (const Variable *v = root_fn->variables; v; v = v->next) {
        if (!v->assigned.name && v->value.type.kind == UNKNOWN) {
            check_error(c, v->site,
                        combine(c->arena, "nothing here states the argument of `", v->name,
                                "`: a call states it in `[]`"));
            solved = false;
        }
    }
    if (solved) {
        if (!root_fn->invalid) {
            settle_expr(c, root_fn->body);
        }
        obligations(c, root_fn);
    }
    for (Function *f = root_fn->first_closure; f; f = f->next_closure) {
        if (!solved || f->invalid) {
            f->invalid = true;
            continue;
        }
        f->result = resolve_type(c->arena, f->result);
        for (size_t i = 0; i < f->arity; i++) {
            f->params[i].type = resolve_type(c->arena, f->params[i].type);
        }
        const Type env = f->params[0].type;
        Record *r = record_of(without_reference(env))->item->value.record;
        for (size_t i = 0; i < r->count; i++) {
            r->members[i].type = resolve_type(c->arena, r->members[i].type);
        }
        if (!layout_fields(r)) {
            check_error(c, f->node, "the closure is too large");
        }
        f->callable = resolve_type(c->arena, f->callable);
        const size_t before = c->syntax->error_count;
        settle_expr(c, f->body);
        obligations(c, f);
        if (before != c->syntax->error_count) {
            f->invalid = true;
        }
    }
    check_coverage(c);
}
