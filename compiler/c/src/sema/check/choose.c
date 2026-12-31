#include "choose.h"
#include "base/arena.h"
#include "comptime.h"
#include "expect.h"
#include "expr.h"
#include "inference.h"
#include "match.h"
#include "reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/when.h"
#include "sema/types/type.h"
#include "syntax/node.h"
#include <assert.h>

typedef struct {
    const Node *value;
    // The names that stand in it, with what its condition binds.
    Binding *bindings;
    // Whether its condition binds names and does not hold: they stand for nothing, so it is not
    // checked.
    bool lacks_names;
} BranchCase;
typedef struct {
    BranchCase *cases;
    size_t count, picked;
    bool has_else;
} Branches;

// Whether the branches that are not chosen are left unchecked, as they may hold for no type but
// theirs: in a turn, and in a function that reflects with the closures and the constants in it.
static bool is_chosen_alone(const Checker *c) {
    return in_turn(c) || (c->function && function_around(c->function)->reflecting);
}
static Expr *check_branch(Checker *c, const BranchCase *branch, Type want, Expect expect) {
    Binding *outer = c->bindings;
    c->bindings = branch->bindings;
    Expr *value = check_as(c, branch->value, want, expect);
    c->bindings = outer;
    return value;
}
static Expr *chosen(Checker *c, const Node *n, Branches of, Type want, Expect expect) {
    if (is_chosen_alone(c)) {
        Expr *value = NULL;
        if (of.picked == of.count) {
            value = make_expr(c, n, LITERAL, unit_type(), NULL);
        } else if (!of.has_else) {
            value = statements(c, n, check_branch(c, &of.cases[of.picked], unit_type(), DISCARD));
        } else {
            value = check_branch(c, &of.cases[of.picked], want, expect);
        }
        return make_expr(c, n, CHOSEN, value->type, value);
    }
    BranchType given = {.type = primitive("Never"), .want = want};
    Expr *e = make_expr(c, n, CHOSEN, unit_type(), NULL);
    Expr **tail = &e->first;
    size_t checked = 0;
    for (size_t i = 0; i < of.count; ++i) {
        if (of.cases[i].lacks_names) {
            continue;
        }
        if (i == of.picked) {
            e->value.chosen = checked;
        }
        ++checked;
        const Expect use = of.has_else ? expect : DISCARD;
        Expr *value = check_branch(c, &of.cases[i], of.has_else ? given.want : unit_type(), use);
        if (!of.has_else) {
            value = statements(c, n, value);
        } else {
            take_branch(c, &given, value);
        }
        *tail = value;
        tail = &value->next;
    }
    if (of.picked == of.count) {
        // The `()` stands last.
        e->value.chosen = checked;
    }
    if (of.has_else) {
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
    Branches of = {
        .cases = NEW(c->arena, BranchCase, count + 1), .picked = count, .has_else = last != NULL};
    Binding *outer = c->bindings;
    const Node *at = inner;
    Module *m = c->module;
    const BuildCondition *remaining = known_at(m, n->first);
    while (at != last) {
        if (at != inner) {
            assume(m, required(at, R_CONDITION), remaining);
        }
        const Node *body = required(at, R_THEN);
        BranchCase found = {.value = body, .bindings = outer};
        if (!c->layout || !c->layout->derived) {
            const Node *definition = at == inner ? n : at;
            const Constant *test = pick_value(c, definition);
            if (!test->value) {
                return (Branches){0};
            }
            if (test->found && c->function->node->kind == N_STRUCT) {
                // The members of a struct are read as they are declared too, where a condition has
                // no value.
                const Binding *first = test->found;
                while (first->outer != test->scope) {
                    first = first->outer;
                }
                unread_name(c, first);
                return (Branches){0};
            }
            if (test->value->value.bits) {
                if (of.picked == count) {
                    of.picked = of.count;
                }
                bind_what_is_found(c, definition, test);
                found.bindings = c->bindings;
                c->bindings = outer;
            } else {
                found.lacks_names = test->found != NULL;
            }
        }
        const BuildFacts facts = condition(c, required(at, R_CONDITION));
        assume(m, body, both(m, remaining, facts.taken));
        remaining = both(m, remaining, facts.missed);
        of.cases[of.count++] = found;
        at = child(at, R_OTHERWISE);
        if (of.picked < of.count && is_chosen_alone(c)) {
            return of;
        }
    }
    if (last) {
        assume(m, last, remaining);
        of.cases[of.count++] = (BranchCase){.value = last, .bindings = outer};
    }
    return of;
}
static Expr *choose_match(Checker *c, const Node *n, const Node *inner, Type want, Expect expect) {
    const Node *arms = child(inner, R_ARMS);
    const Expr *which = pick_value(c, n)->value;
    if (!which) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    const size_t count = node_count(arms);
    assert(which->value.bits < count);
    Branches of = {.cases = NEW(c->arena, BranchCase, count),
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
        of.cases[of.count++] = (BranchCase){.value = body, .bindings = c->bindings};
    }
    return chosen(c, n, of, want, expect);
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
                             .bindings = c->bindings,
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
                if (!picked && (is_chosen_alone(c) || cases.cases[i].lacks_names)) {
                    continue;
                }
                Binding *outer = c->bindings;
                c->bindings = cases.cases[i].bindings;
                expand(c, list, child(cases.cases[i].value, list->role), selected && picked);
                c->bindings = outer;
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
    return (UnrolledList){.first = {.node = list,
                                    .turn = c->turn,
                                    .bindings = c->bindings,
                                    .selected = true,
                                    .original = true},
                          .is_whole = true};
}
void enter_item(Checker *c, const Expansion *item) {
    c->turn = item->turn;
    c->bindings = item->bindings;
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
