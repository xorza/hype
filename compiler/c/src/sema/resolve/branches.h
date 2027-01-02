#pragma once
#include "sema/program/checked.h"
#include "sema/program/reflected.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/loop_frame.h"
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

// Whether `n` is a `comptime` block of fields, and no value.
bool holds_fields(const Node *n);
UnrolledList expand_list(Checker *c, const Node *list, Role role);
// Goes through the items of a list, those that its `comptime` blocks do not select among them.
typedef struct {
    Expansion item;
    bool is_begun;
    // What stands around the list.
    const Turn *turn;
    Binding *bindings;
    LoopFrame unrolled;
} ListCursor;
ListCursor items_of(const Checker *c, const UnrolledList *list);
// Goes to the first item or on to the next, where the names of the loops and the conditions around
// it stand for what they do there. After the last what stands around the list does again.
bool next_item(Checker *c, ListCursor *cursor);
bool is_chosen_alone(const Checker *c);
Branches branches(Checker *c, const Node *n, const Node *inner);
