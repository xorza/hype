#include "check.h"
#include <assert.h>

static const Type unknown = {.name = "?"};
Span list_span(const Node *items) {
    Span span = span_of(items);
    while (items->next) {
        items = items->next;
    }
    span.end = span_of(items).end;
    return span;
}

Expr *check_condition(Checker *c, const Node *n, bool guarded) {
    if (n->kind == N_PAREN) {
        return check_condition(c, required(n, R_INNER), guarded);
    }
    Binding *outer = c->bindings;
    const Type boolean = primitive("bool");
    if (n->kind == N_BINARY && tag_of(n, R_OP) == V_AND) {
        Expr *lhs = check_condition(c, required(n, R_LHS), true);
        lhs->next = check_condition(c, required(n, R_RHS), guarded);
        Expr *e = make_expr(c, n, BINARY, boolean, lhs);
        e->value.op = V_AND;
        if (!guarded) {
            c->bindings = outer;
        }
        return e;
    }
    if (n->kind != N_IS) {
        return check_as(c, n, boolean, GIVEN);
    }
    Expr *value = check_as(c, required(n, R_VALUE), unknown, PLACE);
    const size_t before = c->syntax->problem_count;
    Expr *pat = check_pattern(c, required(n, R_PATTERN), value, outer);
    pat->next = value;
    Expr *e = make_expr(c, n, IS, boolean, pat);
    if (value->type.kind != UNKNOWN && c->syntax->problem_count == before) {
        check_cases(c, e);
    }
    if (!guarded) {
        for (const Binding *b = c->bindings; b != outer; b = b->outer) {
            diagnose(c->syntax,
                     (Problem){.span = b->at->span,
                               .text = combine(c->arena, "nothing can read `", b->name,
                                               "` here: what `is` binds holds after `&&`, and in "
                                               "what an `if` or a `while` guards")});
        }
        c->bindings = outer;
    }
    return e;
}

static void wrong_count(Checker *c, const Node *patterns, size_t arity) {
    Buffer text = {.arena = c->arena};
    write_string(&text, "an arm has a pattern for each value matched: ");
    decimal(&text, arity);
    write_string(&text, ", and this one has ");
    decimal(&text, node_count(patterns));
    repeat(&text, 0, 1);
    diagnose(c->syntax, (Problem){.span = list_span(patterns), .text = text.data});
}

Expr *match_expr(Checker *c, const Node *n, Type want, Expect expect) {
    const Node *sources = required(n, R_SCRUTINEES);
    const Node *arms = child(n, R_ARMS);
    const size_t arity = node_count(sources);
    Expr *values = NULL;
    Expr **tail = &values;
    bool complete = true;
    for (const Node *source = sources; source; source = source->next) {
        *tail = check_as(c, source, unknown, PLACE);
        if ((*tail)->type.kind == UNKNOWN) {
            complete = false;
        }
        tail = &(*tail)->next;
    }
    if (want.kind == UNKNOWN) {
        for (const Node *arm = arms; arm; arm = arm->next) {
            if (arm->kind != N_ARM) {
                continue;
            }
            const Node *value = required(arm, R_VALUE);
            if (value->kind != N_INT && value->kind != N_FLOAT) {
                continue;
            }
            Type ty = hint(c, value);
            if (ty.kind == SIGNED || ty.kind == UNSIGNED || ty.kind == FLOAT) {
                want = ty;
                break;
            }
        }
    }
    Expr *e = make_expr(c, n, MATCH, primitive("Never"), NULL);
    e->value.arity = arity;
    tail = &e->first;
    Binding *outer = c->bindings;
    for (const Node *arm = arms; arm; arm = arm->next) {
        if (arm->kind != N_ARM) {
            check_error(c, arm, "the C bootstrap does not check this yet");
            complete = false;
            continue;
        }
        const Node *patterns = required(arm, R_PATTERNS);
        if (node_count(patterns) != arity) {
            wrong_count(c, patterns, arity);
            complete = false;
            continue;
        }
        Expr *branch = make_expr(c, arm, ARM, unknown, NULL);
        *tail = branch;
        tail = &branch->next;
        Expr **parts = &branch->first;
        const Expr *value = values;
        const size_t before = c->syntax->problem_count;
        for (const Node *pat = patterns; pat; pat = pat->next) {
            assert(value);
            *parts = check_pattern(c, pat, value, outer);
            assert(*parts);
            parts = &(*parts)->next;
            value = value->next;
        }
        if (before != c->syntax->problem_count) {
            for (const Expr *p = branch->first; p; p = p->next) {
                if (p->kind != ALTERNATIVE) {
                    complete = false;
                    break;
                }
            }
        }
        const Node *guard = child(arm, R_GUARD);
        if (guard) {
            Binding *names = c->bindings;
            for (Binding *b = names; b != outer; b = b->outer) {
                b->guarded = true;
            }
            *parts = check_condition(c, guard, true);
            for (Binding *b = names; b != outer; b = b->outer) {
                b->guarded = false;
            }
            branch->value.arm.guard = *parts;
            assert(*parts);
            parts = &(*parts)->next;
        }
        *parts = check_as(c, required(arm, R_VALUE), want, expect);
        branch->type = (*parts)->type;
        if (e->type.kind == NEVER || e->type.kind == UNKNOWN) {
            e->type = branch->type;
        }
        if (want.kind == UNKNOWN && e->type.kind != NEVER) {
            want = e->type;
        }
        c->bindings = outer;
    }
    *tail = values;
    if (complete) {
        check_cases(c, e);
    }
    return e;
}
