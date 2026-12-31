#pragma once
#include "sema/program/checked.h"
#include "sema/program/reflected.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/reflection.h"
#include "syntax/node.h"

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

// Has the names of the loops and the conditions around `item` stand for what they do there.
void enter_item(Checker *c, const Expansion *item);
UnrolledList expand_list(Checker *c, const Node *list, Role role);
bool is_chosen_alone(const Checker *c);
Branches branches(Checker *c, const Node *n, const Node *inner);
