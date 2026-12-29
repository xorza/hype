#include "comptime.h"
#include "inference.h"
#include "reflection.h"
#include "sema/resolve/condition.h"
#include <assert.h>

typedef struct {
    const Node **values;
    size_t count, picked;
    bool has_else;
} Branches;

// Whether the branches that are not chosen are left unchecked, as they may hold for no type but
// theirs: in a turn, and in a function that reflects with the closures and the constants in it.
static bool is_chosen_alone(const Checker *c) {
    return in_turn(c) || (c->function && function_around(c->function)->reflecting);
}
static Expr *chosen(Checker *c, const Node *n, Branches cases, Type want, Expect expect) {
    if (is_chosen_alone(c)) {
        Expr *value = NULL;
        if (cases.picked == cases.count) {
            value = make_expr(c, n, LITERAL, unit_type(), NULL);
        } else if (!cases.has_else) {
            value = statements(c, n, check_as(c, cases.values[cases.picked], unit_type(), DISCARD));
        } else {
            value = check_as(c, cases.values[cases.picked], want, expect);
        }
        return make_expr(c, n, CHOSEN, value->type, value);
    }
    BranchType given = {.type = primitive("Never"), .want = want};
    Expr *e = make_expr(c, n, CHOSEN, unit_type(), NULL);
    e->value.chosen = cases.picked;
    Expr **tail = &e->first;
    for (size_t i = 0; i < cases.count; ++i) {
        const Node *branch = cases.values[i];
        const Expect use = cases.has_else ? expect : DISCARD;
        Expr *value = check_as(c, branch, cases.has_else ? given.want : unit_type(), use);
        if (!cases.has_else) {
            value = statements(c, n, value);
        } else {
            take_branch(c, &given, value);
        }
        *tail = value;
        tail = &value->next;
    }
    if (cases.has_else) {
        e->type = given.type;
    } else {
        *tail = make_expr(c, n, LITERAL, unit_type(), NULL);
    }
    return e;
}
static Branches branches(Checker *c, const Node *n, const Node *inner) {
    const Node *last = inner;
    size_t count = 0;
    while (last && last->kind == N_IF) {
        ++count;
        last = child(last, R_OTHERWISE);
    }
    Branches cases = {.values = (const Node **)NEW(c->arena, const Node *, count + 1),
                      .picked = count,
                      .has_else = last != NULL};
    const Node *at = inner;
    Module *m = c->module;
    const BuildCondition *remaining = known_at(m, n->first);
    while (at != last) {
        if (at != inner) {
            assume(m, required(at, R_CONDITION), remaining);
        }
        if (!c->layout || !c->layout->derived) {
            const Node *definition = at == inner ? n : at;
            Expr *test = pick_value(c, definition);
            if (!test) {
                return (Branches){0};
            }
            if (test->value.bits && cases.picked == count) {
                cases.picked = cases.count;
            }
        }
        const Node *body = required(at, R_THEN);
        const BuildFacts facts = condition(c, required(at, R_CONDITION));
        assume(m, body, both(m, remaining, facts.taken));
        remaining = both(m, remaining, facts.missed);
        cases.values[cases.count++] = body;
        at = child(at, R_OTHERWISE);
        if (cases.picked < cases.count && is_chosen_alone(c)) {
            return cases;
        }
    }
    if (last) {
        assume(m, last, remaining);
        cases.values[cases.count++] = last;
    }
    return cases;
}
static Expr *choose_match(Checker *c, const Node *n, const Node *inner, Type want, Expect expect) {
    const Node *arms = child(inner, R_ARMS);
    Expr *which = pick_value(c, n);
    if (!which) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    const size_t count = node_count(arms);
    assert(which->value.bits < count);
    Branches cases = {.values = (const Node **)NEW(c->arena, const Node *, count),
                      .picked = (size_t)which->value.bits,
                      .has_else = true};
    Module *m = c->module;
    const BuildCondition *remaining = known_at(m, n->first);
    for (const Node *arm = arms; arm; arm = arm->next) {
        const Node *body = required(arm, R_VALUE);
        const BuildFacts facts = arm_facts(c, child(inner, R_SCRUTINEES), child(arm, R_PATTERNS));
        assume(m, body, both(m, remaining, facts.taken));
        if (!child(arm, R_GUARD)) {
            remaining = both(m, remaining, facts.missed);
        }
        cases.values[cases.count++] = body;
    }
    return chosen(c, n, cases, want, expect);
}
Expr *comptime_expr(Checker *c, const Node *n, Type want, Expect expect) {
    const Node *inner = required(n, R_INNER);
    if (inner->kind == N_IF) {
        const Branches cases = branches(c, n, inner);
        return cases.count ? chosen(c, n, cases, want, expect)
                           : make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (inner->kind == N_MATCH) {
        return choose_match(c, n, inner, want, expect);
    }
    assert(inner->kind == N_FOR);
    return turns_block(c, n, inner);
}
typedef struct {
    Role role;
    size_t count;
    bool after_loop, is_whole;
    Expansion **tail;
} ListBuilder;
static void expand(Checker *c, ListBuilder *list, const Node *nodes, bool selected) {
    for (const Node *n = nodes; n; n = n->next) {
        if (n->kind != N_COMPTIME) {
            Expansion *e = NEW(c->arena, Expansion, 1);
            *e = (Expansion){.node = n,
                             .turn = c->turn,
                             .selected = selected,
                             .after_loop = list->after_loop,
                             .prefix = list->count};
            if (selected) {
                ++list->count;
            }
            *list->tail = e;
            list->tail = &e->next;
            continue;
        }
        const Node *inner = required(n, R_INNER);
        if (inner->kind == N_IF) {
            const Branches cases = branches(c, n, inner);
            list->is_whole = list->is_whole && (cases.count || !selected);
            const size_t before = list->count;
            size_t after = before;
            for (size_t i = 0; i < cases.count; ++i) {
                list->count = before;
                const bool picked = (c->layout && c->layout->derived) || i == cases.picked;
                if (!picked && is_chosen_alone(c)) {
                    continue;
                }
                expand(c, list, child(cases.values[i], list->role), selected && picked);
                if (picked) {
                    after = list->count;
                }
            }
            list->count = after;
        } else if (inner->kind == N_FOR) {
            const Turn *outer = c->turn;
            const Turns loop = turns(c, inner);
            list->is_whole = list->is_whole && (loop.is_known || !selected);
            for (size_t i = 0; i < loop.count; ++i) {
                c->turn = &loop.first[i];
                expand(c, list, child(required(inner, R_BODY), list->role), selected);
            }
            c->turn = outer;
            list->after_loop = list->after_loop || selected;
        }
    }
}
UnrolledList expand_list(Checker *c, const Node *list, Role role) {
    for (const Node *n = list; n; n = n->next) {
        if (n->kind == N_COMPTIME) {
            Expansion *head = NULL;
            ListBuilder b = {.role = role, .is_whole = true, .tail = &head};
            expand(c, &b, list, true);
            if (!b.is_whole && c->function) {
                // What is wrong may be told of elsewhere, and what holds the list lacks a part.
                c->function->invalid = true;
            }
            return (UnrolledList){.first = head ? *head : (Expansion){0}, .is_whole = b.is_whole};
        }
    }
    return (UnrolledList){
        .first = {.node = list, .turn = c->turn, .selected = true, .original = true},
        .is_whole = true};
}
void advance(Expansion *item) {
    if (item->original) {
        ++item->prefix;
        item->node = item->node->next;
    } else if (item->next) {
        *item = *item->next;
    } else {
        item->node = NULL;
    }
}
