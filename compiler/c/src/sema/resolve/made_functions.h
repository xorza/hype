#pragma once
#include "sema/program/checked.h"
#include "sema/program/reflected.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

// What is written in the `comptime` blocks of a block of items, each once, whatever they make of
// it.
typedef struct Written Written;
struct Written {
    const Node *node;
    Written *next;
};
// What is written in `n`, one of them. Nothing of any other item.
const Written *written_in_loops(Arena *arena, const Node *n);
// Whether the items of `block` may stand in a loop.
bool takes_loops(const Node *block);
// Whether a loop made `n`, a copy of what is written.
bool is_made(const Node *n);

// Puts the functions that the loops of `block` make after what is written in it. `self` is the type
// of an `impl`, and has no name in a trait.
void make_functions(Checker *c, const Node *block, Type self);
// What those names stand for as `f` is read, NULL of one that no loop makes.
const Turn *made_turns(Checker *c, const Function *f);
// Whether `n` is the name of a loop that makes `f`.
bool names_made_turn(const Checker *c, const Function *f, const Node *n);
