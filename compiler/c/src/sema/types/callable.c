#include "callable.h"
#include "base/arena.h"
#include "instance.h"
#include "regions.h"
#include "sema/check/effects.h"
#include "sema/check/expr.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/declare.h"
#include "sema/resolve/sources.h"
#include "sema/resolve/traits.h"
#include "sema/resolve/type_read.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type.h"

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
Type signature_type(Arena *arena, Function *f, const Checked *qualify) {
    Buffer name = {.arena = arena};
    bool open = f->result.open;
    Nested nested = count_nested(0, f->result);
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
    // One of C lends nothing.
    const bool foreign = c_function(f) || (f->node && f->node->kind == N_EXTERN_FN_TYPE);
    const bool stated = f->open
                            ? child(f->node, R_FROM) != NULL
                            : !foreign && !(same && meant <= 1) && results &&
                                  (f->given_count < results || f->given[results - 1] >= results);
    write_string(&name, foreign ? "extern fn" : f->waits ? "async fn" : "fn");
    for (size_t i = 0; i < f->effects.passed; i++) {
        write_string(&name, i ? ", dyn " : "{dyn ");
        const Item *item = f->effects.items[i].trait->item;
        write_string(&name, qualify ? qualified_name(arena, qualify, item->module, item->name)
                                    : item->name);
    }
    write_string(&name, f->effects.passed ? "}(" : "(");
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
        open = open || p->type.open;
        nested = count_nested(nested, p->type);
    }
    repeat(&name, ')', 1);
    if (f->result.kind != UNIT) {
        write_string(&name, " -> ");
        if (f->result.kind == UNKNOWN) {
            write_string(&name, "{error}");
        } else {
            write_result(&name, f->result);
        }
    }
    if (stated) {
        sources(&name, f, count);
    }
    repeat(&name, 0, 1);
    return (Type){.kind = foreign ? EXTERN_FUNCTION : FUNCTION_TYPE,
                  .bits = foreign ? 64 : 0,
                  .name = name.data,
                  .data.signature = f,
                  .nested = nested,
                  .open = open};
}
bool holds_unknown(const Function *f) {
    for (size_t i = 0; i < f->arity; i++) {
        if (f->params[i].type.kind == UNKNOWN) {
            return true;
        }
    }
    return f->result.kind == UNKNOWN;
}
bool is_misread(const Function *f) {
    // One of a trait that its bound names is told of there, and says nothing of its own signature.
    for (size_t i = 0; i < f->generics.count; i++) {
        if (f->generics.params[i]->unread_bound) {
            return true;
        }
    }
    return holds_unknown(f);
}
static void leave_open(OpenFns *open, Function *f) {
    f->open = open;
    f->next_open = NULL;
    if (open->last) {
        open->last->next_open = f;
    } else {
        open->first = f;
    }
    open->last = f;
}
Type function_type(Checker *c, const Node *n) {
    const Node *params = child(n, R_PARAMS);
    Function *f = NEW(c->arena, Function, 1);
    *f = (Function){.name = "this `fn`",
                    .module = c->module,
                    .node = n,
                    .waits = n->kind == N_FN_TYPE && tag_of(n, R_ASYNCNESS) == V_ASYNC,
                    .arity = node_count(params),
                    .result = child(n, R_RET) ? read_type(c, required(n, R_RET)) : unit_type()};
    f->params = NEW(c->arena, Binding, f->arity + effects_named(c->module, child(n, R_EFFECTS)));
    bool valid = f->result.kind != UNKNOWN;
    if (n->kind == N_EXTERN_FN_TYPE && f->result.kind != UNIT && f->result.kind != NEVER) {
        external_type(c, required(n, R_RET), f->result);
    }
    for (size_t i = 0; params; i++, params = params->next) {
        const bool named = params->kind == N_PARAM;
        const Token *at = named ? token_of(params, R_NAME) : params->first;
        const char *name = NULL;
        if (named) {
            name = token_text(c->syntax, at);
        } else {
            Buffer id = {.arena = c->arena};
            label(&id, i);
            repeat(&id, 0, 1);
            name = id.data;
        }
        Type type = read_type(c, named ? required(params, R_TY) : params);
        if (n->kind == N_EXTERN_FN_TYPE) {
            external_type(c, params, type);
        }
        f->params[i] =
            (Binding){.at = at, .name = name, .type = type, .function = f, .slot = i + 1};
        if (type.kind == UNKNOWN) {
            valid = false;
        }
    }
    if (n->kind == N_EXTERN_FN_TYPE) {
        return valid ? signature_type(c->arena, f, NULL) : unknown_type();
    }
    read_effects(c, f);
    effect_parameters(c, f);
    ThreadMarks marks = LOCAL_ONLY;
    if (!thread_marks(c, n, &marks) || f->unread_signature || !named_sources(c, f)) {
        return unknown_type();
    }
    if (has_read(c->checked, REFERENCES_READ)) {
        valid = held_sources(c, f) && valid;
    } else {
        leave_open(&c->checked->open_fns, f);
    }
    if (!valid || f->unread_signature) {
        return unknown_type();
    }
    return thread_type(c->arena, signature_type(c->arena, f, NULL), marks);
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
    if (holds_unknown(f)) {
        return unknown_type();
    }
    if (old->open) {
        // By the rule a type parameter counts for nothing, whatever is put in for it.
        f->written = old->written ? old->written : old;
        leave_open(old->open, f);
    } else {
        signature_regions(arena, old, f);
    }
    return thread_type(arena, signature_type(arena, f, NULL), pattern.threads);
}
