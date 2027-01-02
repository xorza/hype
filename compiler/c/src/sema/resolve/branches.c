#include "branches.h"
#include "base/arena.h"
#include "checker.h"
#include "condition.h"
#include "constant.h"
#include "loop_frame.h"
#include "names.h"
#include "reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/reflected.h"
#include "syntax/node.h"
#include "when.h"

// Whether the branches that are not chosen are left unchecked, as they may hold for no type but
// theirs: in a turn, and in a function that reflects with the closures and the constants in it.
bool is_chosen_alone(const Checker *c) {
    return in_turn(c) || (c->function && function_around(c->function)->reflecting);
}

Branches branches(Checker *c, const Node *n, const Node *inner) {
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

bool holds_fields(const Node *n) {
    const Node *inner = n->kind == N_COMPTIME ? required(n, R_INNER) : NULL;
    if (!inner || (inner->kind != N_IF && inner->kind != N_FOR)) {
        return false;
    }
    return required(inner, inner->kind == N_IF ? R_THEN : R_BODY)->kind == N_FIELDS;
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

ListCursor items_of(const Checker *c, const UnrolledList *list) {
    return (ListCursor){.item = list->first,
                        .turn = c->turn,
                        .bindings = c->bindings,
                        .unrolled = {.kind = UNROLLED, .outer = c->frame}};
}
bool next_item(Checker *c, ListCursor *cursor) {
    if (cursor->is_begun) {
        advance(&cursor->item);
    }
    cursor->is_begun = true;
    const bool is_item = cursor->item.node != NULL;
    c->turn = is_item ? cursor->item.turn : cursor->turn;
    c->bindings = is_item ? cursor->item.bindings : cursor->bindings;
    c->frame = c->turn == cursor->turn ? cursor->unrolled.outer : &cursor->unrolled;
    return is_item;
}
