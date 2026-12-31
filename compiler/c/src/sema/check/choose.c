#include "choose.h"
#include "base/arena.h"
#include "expect.h"
#include "expr.h"
#include "inference.h"
#include "reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/branches.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/constant.h"
#include "sema/resolve/when.h"
#include "sema/types/type.h"
#include "syntax/node.h"
#include <assert.h>

static Expr *check_branch(Checker *c, const BranchCase *branch, Expect expect) {
    Binding *outer = c->bindings;
    c->bindings = branch->bindings;
    Expr *value = check_as(c, branch->value, expect);
    c->bindings = outer;
    return value;
}
static Expr *chosen(Checker *c, const Node *n, Branches of, Expect expect) {
    if (is_chosen_alone(c)) {
        Expr *value = NULL;
        if (of.picked == of.count) {
            value = make_expr(c, n, LITERAL, unit_type(), NULL);
        } else if (!of.has_else) {
            value = statements(
                c, n, check_branch(c, &of.cases[of.picked], expects(unit_type(), DISCARD)));
        } else {
            value = check_branch(c, &of.cases[of.picked], expect);
        }
        return make_expr(c, n, CHOSEN, value->type, value);
    }
    BranchType given = {.type = primitive("Never"), .place = expect};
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
        const Expect taken = of.has_else ? given.place : expects(unit_type(), DISCARD);
        Expr *value = check_branch(c, &of.cases[i], taken);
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
static Expr *choose_match(Checker *c, const Node *n, const Node *inner, Expect expect) {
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
    return chosen(c, n, of, expect);
}
Expr *comptime_expr(Checker *c, const Node *n, Expect expect) {
    const Node *inner = required(n, R_INNER);
    if (inner->kind == N_IF) {
        const Branches cases = branches(c, n, inner);
        return cases.count ? chosen(c, n, cases, expect)
                           : make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (inner->kind == N_MATCH) {
        return choose_match(c, n, inner, expect);
    }
    assert(inner->kind == N_FOR);
    return turns_block(c, n, inner);
}
