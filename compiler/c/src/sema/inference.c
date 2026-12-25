#include "inference.h"
#include "comptime.h"
#include "dynamic.h"
#include "instance.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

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
bool infer_missing(Checker *c, const Node *n, Generics args) {
    if (!c->function) {
        return complete_arguments(c, n, args);
    }
    Function *owner = c->function->enclosing ? c->function->enclosing : c->function;
    for (size_t i = 0; i < args.count; i++) {
        if (args.args[i].type.kind != UNKNOWN) {
            continue;
        }
        Parameter *p = args.params[i];
        Variable *v = NEW(c->arena, Variable, 1);
        *v = (Variable){.site = n, .name = p->name, .next = owner->variables};
        owner->variables = v;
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
static bool same_value(Argument a, Argument b) {
    a = resolve_value(a);
    b = resolve_value(b);
    if (a.symbol == b.symbol && a.bits == b.bits) {
        return true;
    }
    if (a.symbol && a.symbol->inferred) {
        a.symbol->inferred->value = b;
        return true;
    }
    if (b.symbol && b.symbol->inferred) {
        b.symbol->inferred->value = a;
        return true;
    }
    return false;
}
static Type root(Type type) {
    while (type.kind == INFER_TYPE) {
        assert(type.variable);
        if (type.variable->assigned.kind == UNKNOWN) {
            break;
        }
        type = type.variable->assigned;
    }
    return type;
}
Type resolve_type(Arena *arena, Type type) {
    type = root(type);
    if (!type.variable || type.kind == INFER_TYPE) {
        return type;
    }
    return substitute(arena, (Generics){0}, type);
}
static bool contains(Type type, const Variable *needle, size_t depth) {
    type = root(type);
    if (!type.variable) {
        return false;
    }
    if (type.kind == INFER_TYPE) {
        return type.variable == needle;
    }
    if (depth >= 256) {
        return true;
    }
    if (type.element) {
        return contains(*type.element, needle, depth + 1);
    }
    if (type.kind == FUNCTION_TYPE) {
        const Function *f = type.signature;
        for (size_t i = 0; i < f->arity; i++) {
            if (contains(f->params[i].type, needle, depth + 1)) {
                return true;
            }
        }
        return contains(f->result, needle, depth + 1);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < type.record->count; i++) {
            if (contains(type.record->members[i].type, needle, depth + 1)) {
                return true;
            }
        }
        return false;
    }
    const Generics g = type.dynamic ? type.dynamic->args : type.record->generics;
    for (size_t i = 0; i < g.count; i++) {
        if (contains(g.args[i].type, needle, depth + 1)) {
            return true;
        }
    }
    return false;
}
static bool unify(Type a, Type b, size_t depth) {
    if (depth >= 256) {
        return false;
    }
    a = root(a);
    b = root(b);
    if (a.kind == UNKNOWN || b.kind == UNKNOWN || b.kind == NEVER || same_type(a, b)) {
        return true;
    }
    if (a.kind == INFER_TYPE || b.kind == INFER_TYPE) {
        Variable *v = a.kind == INFER_TYPE ? a.variable : b.variable;
        Type value = a.kind == INFER_TYPE ? b : a;
        if (contains(value, v, depth)) {
            return false;
        }
        v->assigned = value;
        return true;
    }
    if (a.kind != b.kind || (!a.variable && !b.variable)) {
        return false;
    }
    if (a.element) {
        if (a.kind == ARRAY_TYPE &&
            !same_value(
                (Argument){.type = primitive("usize"), .bits = a.count, .symbol = a.parameter},
                (Argument){.type = primitive("usize"), .bits = b.count, .symbol = b.parameter})) {
            return false;
        }
        return unify(*a.element, *b.element, depth + 1);
    }
    if (a.kind == FUNCTION_TYPE) {
        const Function *x = a.signature, *y = b.signature;
        if (x->arity != y->arity || x->effects.passed != y->effects.passed) {
            return false;
        }
        for (size_t i = 0; i < x->arity; i++) {
            if (!unify(x->params[i].type, y->params[i].type, depth + 1)) {
                return false;
            }
        }
        return unify(x->result, y->result, depth + 1);
    }
    if (a.kind == TUPLE_TYPE) {
        if (a.record->count != b.record->count) {
            return false;
        }
        for (size_t i = 0; i < a.record->count; i++) {
            const Member *x = &a.record->members[i], *y = &b.record->members[i];
            if (strcmp(x->name, y->name) != 0 || !unify(x->type, y->type, depth + 1)) {
                return false;
            }
        }
        return true;
    }
    if (a.dynamic ? a.dynamic->trait != b.dynamic->trait
                  : !a.record || a.record->item != b.record->item) {
        return false;
    }
    const Generics x = a.dynamic ? a.dynamic->args : a.record->generics;
    const Generics y = b.dynamic ? b.dynamic->args : b.record->generics;
    for (size_t i = 0; i < x.count; i++) {
        if (!same_value(x.args[i], y.args[i]) ||
            !unify(x.args[i].type, y.args[i].type, depth + 1)) {
            return false;
        }
    }
    return true;
}
bool equate(Type left, Type right) {
    return unify(left, right, 0);
}

static void settle_expr(Checker *c, Expr *expr) {
    const bool pending = expr->kind == ERASE && (expr->type.variable || expr->first->type.variable);
    Type type = resolve_type(c->arena, expr->type);
    expr->type = type;
    if (expr->kind == CALL && expr->value.callee) {
        Function *callee = expr->value.callee;
        if (callee->origin && open_argument(callee->generics)) {
            Generics args = substitute_arguments(c->arena, (Generics){0}, callee->generics);
            (void)check_bounds(c, expr->node, args);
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
    } else if (expr->kind == VARIANT && type.record && expr->value.variant) {
        expr->value.variant = &type.record->variants[expr->value.variant->index];
    }
    for (Expr *item = expr->first; item; item = item->next) {
        settle_expr(c, item);
        if (item->label && type.record && item->label->index < type.record->count) {
            item->label = &type.record->members[item->label->index];
        }
    }
    if (pending && reference(type) && type.element->kind == DYN_TYPE &&
        reference(expr->first->type)) {
        if (!check_erasure(c, expr->node, *type.element, *expr->first->type.element)) {
            c->function->invalid = true;
        }
    }
    if (expr->kind == PROJECT && expr->first && expr->first->type.record && expr->value.member) {
        expr->value.member = &expr->first->type.record->members[expr->value.member->index];
    }
    if (expr->kind == CALL_FN && expr->first) {
        Type base = expr->first->type;
        if (reference(base)) {
            base = *base.element;
        }
        if (base.kind == FUNCTION_TYPE) {
            expr->value.callee = base.signature;
        }
    }
}
void settle_body(Checker *c) {
    Function *root_fn = c->function;
    if (!root_fn->variables) {
        return;
    }
    const Node *previous = NULL;
    bool solved = true;
    for (const Variable *v = root_fn->variables; v; v = v->next) {
        if (v->assigned.kind == UNKNOWN && v->value.type.kind == UNKNOWN) {
            if (v->site != previous) {
                check_error(c, v->site,
                            combine(c->arena, "nothing here states the argument of `", v->name,
                                    "`: a call states it in `[]`"));
                previous = v->site;
            }
            solved = false;
        }
    }
    if (solved && !root_fn->invalid) {
        settle_expr(c, root_fn->body);
    }
    for (Function *f = root_fn->first_closure; f; f = f->next_closure) {
        if (!solved || root_fn->invalid) {
            f->invalid = true;
            continue;
        }
        f->result = resolve_type(c->arena, f->result);
        for (size_t i = 0; i < f->arity; i++) {
            f->params[i].type = resolve_type(c->arena, f->params[i].type);
        }
        const Type env = f->params[0].type;
        Record *r = (reference(env) ? env.element->record : env.record)->item->value.record;
        for (size_t i = 0; i < r->count; i++) {
            r->members[i].type = resolve_type(c->arena, r->members[i].type);
        }
        if (!layout_fields(r)) {
            check_error(c, f->node, "the closure is too large");
        }
        f->callable = resolve_type(c->arena, f->callable);
        settle_expr(c, f->body);
    }
}
