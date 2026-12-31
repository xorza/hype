#pragma once
#include "base/arena.h"
#include "sema/borrowck/loans.h"
#include "sema/mir/mir.h"

// What a walk found of a region: the one it was reached from, and what gave it the value, or NULL
// where that holds of any value of a type.
typedef struct {
    size_t walk;
    const Instruction *by;
    const Lifetime *from, *next;
} Met;
// A walk over the regions of a body, which it leaves as they are. One after another may be made in
// the memory of one.
typedef struct {
    Met *met;
    size_t walk;
    const Lifetime *first, *last;
} Search;

Search new_search(const Loans *loans);
// Finds each region that may keep what `start` refers to, `start` itself first, by the shortest
// way, which tells the last assignment that is to blame. Where `through` is given, the way goes on
// from no local that it does not name.
void reach(Search *s, const Lifetime *start, const bool *through);
// Finds what `start` is promised to outlive, and itself.
void reach_promised(Search *s, const Lifetime *start);
// Adds what `start` is promised to outlive to what was found.
void add_promised(Search *s, const Lifetime *start);
void forget(Search *s);
bool has_met(const Search *s, const Lifetime *region);
const Lifetime *next_met(const Search *s, const Lifetime *region);
const Lifetime *met_from(const Search *s, const Lifetime *region);
const Instruction *met_by(const Search *s, const Lifetime *region);
