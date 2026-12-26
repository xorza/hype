#include "callable.h"
#include "effects.h"
#include "instance.h"
#include "regions.h"
#include "traits.h"
#include <string.h>

static const Type unknown = {.name = "?"};
static void label(Buffer *out, size_t i) {
    repeat(out, 'p', 1);
    decimal(out, i);
}
static void sources(Buffer *out, const Function *f, size_t count) {
    if (!count) {
        write_string(out, " from static");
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
    Nested nested = count_nested((Nested){0}, f->result);
    size_t count = 0;
    bool same = true;
    size_t meant = 0;
    const size_t results = region_count(f->result);
    for (size_t i = 0; i < f->arity; ++i) {
        const Binding *p = &f->params[i];
        count += p->source != NO_BORROW;
        const bool holds = !p->effect && region_count(p->type) > 0;
        meant += holds;
        same = same && p->source == (holds ? BORROW_PARAM : NO_BORROW);
    }
    const bool stated = !(same && meant <= 1) && results &&
                        (f->given_count < results || f->given[results - 1] >= results);
    write_string(&name, "fn(");
    for (size_t i = 0; i < f->arity - f->effects.passed; i++) {
        const Binding *p = &f->params[i];
        if (i) {
            write_string(&name, ", ");
        }
        if (stated && p->source != NO_BORROW) {
            label(&name, i);
            write_string(&name, ": ");
        }
        write_string(&name, p->type.kind == UNKNOWN ? "{error}" : nested_type_name(p->type));
        if (p->type.variable) {
            variable = p->type.variable;
        }
        nested = count_nested(nested, p->type);
    }
    repeat(&name, ')', 1);
    if (f->result.kind != UNIT) {
        write_string(&name, " -> ");
        if (f->result.kind == UNKNOWN) {
            write_string(&name, "{error}");
        } else {
            write_type_part(&name, f->result, FUNCTION_RESULT);
        }
    }
    if (stated) {
        sources(&name, f, count);
    }
    for (size_t i = 0; i < f->effects.count; i++) {
        write_string(&name, i ? ", dyn " : " uses dyn ");
        write_string(&name, f->effects.items[i].trait->item->name);
    }
    repeat(&name, 0, 1);
    return (Type){.kind = FUNCTION_TYPE,
                  .name = name.data,
                  .data.signature = f,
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
    ThreadMarks marks = LOCAL_ONLY;
    if (!thread_marks(c, n, &marks) || !result_sources(c, f) || !valid) {
        return unknown;
    }
    return thread_type(c->arena, signature_type(c->arena, f), marks);
}
// Whether the same references of two signatures of one shape are given, and the same are of each
// call alone.
bool same_given(const Function *a, const Function *b) {
    return a->given_count == b->given_count &&
           (!a->given_count || !memcmp(a->given, b->given, a->given_count * sizeof(*a->given)));
}
bool same_signature(const Function *a, const Function *b) {
    if (a == b) {
        return true;
    }
    if (a->arity != b->arity || a->effects.passed != b->effects.passed || !same_given(a, b) ||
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
// A function taking a fresh reference on every call can also accept a fixed one.
// Every reference it gives, and every one it may keep, must still be permitted.
bool accepts_regions(const Function *given, const Function *target) {
    const size_t results = region_count(target->result);
    for (size_t i = 0; i < given->given_count; ++i) {
        if (!given_region(target, given->given[i])) {
            return false;
        }
    }
    for (size_t i = 0; i < target->given_count && target->given[i] < results; ++i) {
        if (!given_region(given, target->given[i])) {
            return false;
        }
    }
    Function fitted = *given;
    fitted.given_count = target->given_count;
    fitted.given = target->given;
    return same_signature(&fitted, target);
}
Type substitute_function(Arena *arena, Generics args, Type pattern) {
    const Function *old = signature_of(pattern);
    Function *f = NEW(arena, Function, 1);
    *f = *old;
    f->result = substitute(arena, args, f->result);
    f->params = NEW(arena, Binding, f->arity);
    for (size_t i = 0; i < f->arity; i++) {
        f->params[i] = old->params[i];
        f->params[i].function = f;
        f->params[i].type = substitute(arena, args, old->params[i].type);
    }
    signature_regions(arena, old, f);
    return thread_type(arena, signature_type(arena, f), pattern.threads);
}
