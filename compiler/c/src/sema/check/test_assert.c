#include "test_assert.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/text.h"
#include "syntax/node.h"
#include <stdbool.h>

// Whether `b` was there before the code at `n`.
static bool is_outside(const Node *n, const Binding *b) {
    return !b->at || b->at < n->first || b->at > n->last;
}

// The name of the binding that `place` is in, or is reached through, where it was there before the
// code at `n`.
static const char *of_outside(const Node *n, const Expr *place) {
    for (;;) {
        switch (place->kind) {
        case PROJECT:
        case INDEX:
        case SLICE:
        case DEREF:
        case UNSIZE:
        case ERASE:
        case UNMARK:
        case TO_POINTER:
        case BORROW:
            place = place->first;
            break;
        case BINDING:
            return is_outside(n, place->value.binding) ? place->value.binding->name : NULL;
        default:
            return NULL;
        }
    }
}

// What `e` does to what is around the code at `n`. NULL: nothing.
static const char *change(Checker *c, const Node *n, const Expr *e, bool in_loop) {
    const bool changes = (e->kind == BORROW && e->type.kind == MUT_REF) ||
                         (e->kind == BINARY && e->value.op >= V_ASSIGN);
    if (e->kind == TAKE || changes) {
        const char *name = of_outside(n, e->first);
        return name ? COMBINE(c->arena, e->kind == TAKE ? "give away `" : "change `", name, "`")
                    : NULL;
    }
    if (e->kind == BINDING && e->value.binding->effect && is_outside(n, e->value.binding)) {
        return COMBINE(c->arena, "use `", e->value.binding->effect->item->name, "`");
    }
    const bool leaves =
        e->kind == RETURN || ((e->kind == BREAK || e->kind == CONTINUE) && !in_loop);
    return leaves ? "leave the code around it" : NULL;
}

// Tells the first of what in `e` changes something, and whether there is one.
static bool tell_change(Checker *c, const Node *n, const Expr *e, bool in_loop) {
    const char *how = change(c, n, e, in_loop);
    if (how) {
        check_error(c, e->node,
                    COMBINE(c->arena,
                            "what `test_assert` is given is evaluated in the tests alone, so it "
                            "may not ",
                            how));
        return true;
    }
    in_loop = in_loop || e->kind == WHILE || e->kind == LOOP;
    for (const Expr *part = e->first; part; part = part->next) {
        if (tell_change(c, n, part, in_loop)) {
            return true;
        }
    }
    return false;
}

Expr *only_in_tests(Checker *c, const Node *n, Expr *called, size_t error_count) {
    if (c->syntax->problems.error_count == error_count) {
        (void)tell_change(c, n, called, false);
    }
    Expr *e = make_expr(c, n, CHOSEN, unit_type(), called);
    called->next = make_expr(c, n, LITERAL, unit_type(), NULL);
    e->value.chosen = 1;
    return e;
}
