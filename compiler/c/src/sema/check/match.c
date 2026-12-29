#include "inference.h"
#include "reflection.h"
#include <assert.h>

Span list_span(const Node *items) {
    Span span = span_of(items);
    while (items->next) {
        items = items->next;
    }
    span.end = span_of(items).end;
    return span;
}

static const Binding *first_bound(const Expr *pat) {
    if (pat->kind == BOUND) {
        return pat->value.binding;
    }
    if (pat->kind == WILD) {
        return NULL;
    }
    for (const Expr *part = pat->first; part; part = part->next) {
        const Binding *found = first_bound(part);
        if (found) {
            return found;
        }
    }
    return NULL;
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
        return check_as(c, n, boolean, PLACE);
    }
    Expr *value = check_as(c, required(n, R_VALUE), unknown_type(), PLACE);
    if (destructures(c, required(n, R_PATTERN))) {
        value = pattern_subject(c, value);
    }
    const size_t variants = c->variant_patterns;
    Expr *pat = check_pattern(c, required(n, R_PATTERN), value->type, outer);
    check_parts(c, pat, value);
    (void)lends_part(c, pat, value);
    pat->next = value;
    Expr *e = make_expr(c, n, IS, boolean, pat);
    e->value.arm->looped = c->variant_patterns != variants;
    if (pat->type.kind != UNKNOWN && value->type.kind != UNKNOWN) {
        record_match(c, e);
    }
    if (!guarded) {
        const Binding *b = first_bound(pat);
        if (b) {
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
    bool needs_ownership = false;
    const bool picking = n == c->picking;
    size_t index = 0;
    for (const Node *source = sources; source; source = source->next) {
        *tail = check_as(c, source, unknown_type(), PLACE);
        needs_ownership =
            needs_ownership || must_close((*tail)->type) || has_destructor((*tail)->type);
        if ((*tail)->type.kind == UNKNOWN) {
            complete = false;
        }
        tail = &(*tail)->next;
    }
    const Turn *saved = c->turn;
    const size_t before_arms = c->syntax->error_count;
    const Expansion items = expand_list(c, arms, R_ARMS);
    if (before_arms != c->syntax->error_count) {
        complete = false;
    }
    if (needs_ownership) {
        bool *split = NEW(c->arena, bool, arity);
        for (size_t i = 0; i < arity; i++) {
            split[i] = false;
        }
        for (Expansion it = items; it.node; advance(&it)) {
            if (!it.selected) {
                continue;
            }
            size_t i = 0;
            for (const Node *pat = child(it.node, R_PATTERNS); pat && i < arity;
                 pat = pat->next, i++) {
                split[i] = split[i] || destructures(c, pat);
            }
        }
        size_t column = 0;
        for (Expr **subject = &values; *subject; subject = &(*subject)->next) {
            assert(column < arity);
            if (split[column++]) {
                Expr *value = *subject;
                Expr *next = value->next;
                value->next = NULL;
                *subject = pattern_subject(c, value);
                (*subject)->next = next;
            }
        }
    }
    // Which of the values an arm has lent a part of, as what is wrong with one is told of once.
    bool *lent = NEW(c->arena, bool, arity);
    for (size_t i = 0; i < arity; i++) {
        lent[i] = false;
    }
    BranchType given = {.type = primitive("Never"), .want = want};
    Expr *e = make_expr(c, n, MATCH, given.type, NULL);
    e->value.arity = arity;
    tail = &e->first;
    Binding *outer = c->bindings;
    bool looped = false;
    LoopFrame unrolled = {.kind = UNROLLED, .outer = c->frame};
    for (Expansion it = items; it.node; advance(&it)) {
        const Node *arm = it.node;
        c->turn = it.turn;
        c->frame = it.turn == saved ? unrolled.outer : &unrolled;
        const Node *patterns = required(arm, R_PATTERNS);
        const bool aligned = node_count(patterns) == arity;
        if (!aligned) {
            wrong_count(c, patterns, arity);
            complete = false;
        }
        Expr *branch = make_expr(c, arm, ARM, unknown_type(), NULL);
        branch->value.arm->looped = looped || it.after_loop;
        const size_t variants = c->variant_patterns;
        if (it.selected) {
            *tail = branch;
            tail = &branch->next;
        }
        Expr **parts = &branch->first;
        const Expr *value = values;
        const size_t before = c->syntax->error_count;
        for (const Node *pat = patterns; pat; pat = pat->next) {
            const Expr *subject =
                aligned ? value : make_expr(c, pat, LITERAL, unknown_type(), NULL);
            assert(subject);
            *parts = check_pattern(c, pat, subject->type, outer);
            assert(*parts);
            if ((*parts)->type.kind == UNKNOWN) {
                complete = false;
            }
            parts = &(*parts)->next;
            if (aligned) {
                value = value->next;
            }
        }
        looped = looped || (it.selected && c->variant_patterns != variants);
        if (before != c->syntax->error_count) {
            for (const Expr *p = branch->first; p; p = p->next) {
                if (p->kind != ALTERNATIVE || p->type.kind == UNKNOWN ||
                    c->variant_patterns != variants) {
                    complete = false;
                    break;
                }
            }
        }
        if (aligned) {
            Expr *subject = values;
            size_t column = 0;
            for (const Expr *p = branch->first; p; p = p->next, subject = subject->next) {
                assert(subject);
                check_parts(c, p, subject);
                lent[column] = lent[column] || lends_part(c, p, subject);
                ++column;
            }
        }
        if (picking) {
            for (const Binding *b = c->bindings; b != outer; b = b->outer) {
                diagnose(c->syntax,
                         (Problem){.span = b->at->span,
                                   .text = combine(c->arena, "`", b->name,
                                                   "` would be a new name here, and an arm of a "
                                                   "`comptime match` binds none")});
            }
        }
        const Node *guard = child(arm, R_GUARD);
        if (guard) {
            Binding *names = c->bindings;
            for (Binding *b = names; b != outer; b = b->outer) {
                b->guarded = true;
            }
            *parts = check_condition(c, guard, !picking);
            for (Binding *b = names; b != outer; b = b->outer) {
                b->guarded = false;
            }
            branch->value.arm->guard = *parts;
            assert(*parts);
            if ((*parts)->type.kind == UNKNOWN) {
                complete = false;
            }
            parts = &(*parts)->next;
        }
        if (picking) {
            *parts = make_expr(c, arm, LITERAL, primitive("usize"), NULL);
            (*parts)->value.bits = index++;
        } else {
            *parts = check_tail(c, required(arm, R_VALUE), given.want, expect);
        }
        branch->type = (*parts)->type;
        c->bindings = outer;
        if (!it.selected) {
            continue;
        }
        take_branch(c, &given, branch);
    }
    e->type = given.type;
    c->turn = saved;
    c->frame = unrolled.outer;
    *tail = values;
    if (complete) {
        record_match(c, e);
    }
    return e;
}
