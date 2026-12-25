#include "callable.h"
#include "effects.h"
#include "instance.h"
#include "traits.h"
#include <string.h>

static const Type unknown = {.name = "?"};
static void label(Buffer *out, size_t i) {
    repeat(out, 'p', 1);
    decimal(out, i);
}
static void sources(Buffer *out, const Function *f, size_t count) {
    if (!count) {
        if (f->node->kind == N_FN_TYPE && child(f->node, R_FROM) &&
            child(f->node, R_FROM)->kind == N_STATIC) {
            write_string(out, " from static");
        }
        return;
    }
    write_string(out, count > 1 ? " from (" : " from ");
    size_t shown = 0;
    for (size_t i = 0; i < f->arity; i++) {
        const Binding *p = &f->params[i];
        if (p->source == NO_BORROW) {
            continue;
        }
        if (shown++) {
            write_string(out, ", ");
        }
        if (p->source == BORROW_INNER) {
            write_string(out, "inner(");
        }
        if (p->effect) {
            write_string(out, p->name);
        } else {
            label(out, i);
        }
        if (p->source == BORROW_INNER) {
            repeat(out, ')', 1);
        }
    }
    if (count > 1) {
        repeat(out, ')', 1);
    }
}
Type signature_type(Arena *arena, Function *f) {
    Buffer name = {.arena = arena};
    Variable *variable = f->result.variable;
    size_t nested = f->result.nested + 1;
    size_t count = 0;
    bool explicit_source = false;
    for (size_t i = 0; i < f->arity; ++i) {
        count += f->params[i].source != NO_BORROW;
        explicit_source = explicit_source || f->params[i].from;
    }
    if (count == 1 && !explicit_source) {
        count = 0;
    }
    write_string(&name, "fn(");
    for (size_t i = 0; i < f->arity - f->effects.passed; i++) {
        const Binding *p = &f->params[i];
        if (i) {
            write_string(&name, ", ");
        }
        if (count && p->source != NO_BORROW) {
            label(&name, i);
            write_string(&name, ": ");
        }
        write_string(&name, p->type.name);
        if (p->type.variable) {
            variable = p->type.variable;
        }
        nested += p->type.nested + 1;
    }
    repeat(&name, ')', 1);
    if (f->result.kind != UNIT) {
        write_string(&name, " -> ");
        write_string(&name, f->result.name);
    }
    sources(&name, f, count);
    for (size_t i = 0; i < f->effects.count; i++) {
        write_string(&name, i ? ", dyn " : " uses dyn ");
        write_string(&name, f->effects.items[i].trait->item->name);
    }
    repeat(&name, 0, 1);
    return (Type){.kind = FUNCTION_TYPE,
                  .name = name.data,
                  .signature = f,
                  .nested = nested,
                  .variable = variable};
}
Type function_type(Checker *c, const Node *n) {
    const Node *params = child(n, R_PARAMS);
    Function *f = NEW(c->arena, Function, 1);
    *f = (Function){.name = "this `fn`",
                    .module = c->module,
                    .node = n,
                    .arity = node_count(params),
                    .result = child(n, R_RET) ? read_type(c, required(n, R_RET))
                                              : (Type){.kind = UNIT, .name = "()"}};
    f->params = NEW(c->arena, Binding, f->arity + node_count(child(n, R_USES)));
    bool valid = f->result.kind != UNKNOWN;
    for (size_t i = 0; params; i++, params = params->next) {
        const bool named = params->kind == N_PARAM;
        const Token *at = named ? token_of(params, R_NAME) : params->first;
        const char *name = NULL;
        if (named) {
            name = copy_text(c->arena, spelling(c->syntax, at));
        } else {
            Buffer id = {.arena = c->arena};
            label(&id, i);
            repeat(&id, 0, 1);
            name = id.data;
        }
        Type type = read_type(c, named ? required(params, R_TY) : params);
        f->params[i] =
            (Binding){.at = at, .name = name, .type = type, .function = f, .slot = i + 1};
        if (type.kind == UNKNOWN) {
            valid = false;
        }
    }
    read_effects(c, f);
    effect_parameters(c, f);
    if (!valid) {
        return unknown;
    }
    result_sources(c, f);
    return thread_type(c->arena, signature_type(c->arena, f), thread_marks(c, n));
}
bool same_signature(const Function *a, const Function *b) {
    if (a == b) {
        return true;
    }
    if (a->arity != b->arity || a->effects.passed != b->effects.passed ||
        !same_type(a->result, b->result)) {
        return false;
    }
    for (size_t i = 0; i < a->arity; i++) {
        const Binding *x = &a->params[i], *y = &b->params[i];
        if (x->source != y->source || x->effect != y->effect || !same_type(x->type, y->type)) {
            return false;
        }
    }
    return true;
}
Type substitute_function(Arena *arena, Generics args, Type pattern) {
    const Function *old = pattern.signature;
    Function *f = NEW(arena, Function, 1);
    *f = *old;
    f->result = substitute(arena, args, f->result);
    f->params = NEW(arena, Binding, f->arity);
    for (size_t i = 0; i < f->arity; i++) {
        f->params[i] = old->params[i];
        f->params[i].function = f;
        f->params[i].type = substitute(arena, args, old->params[i].type);
    }
    return thread_type(arena, signature_type(arena, f), pattern.threads);
}
