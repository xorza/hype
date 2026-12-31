#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include <stddef.h>

// Leaves one of each kind of the blocks that only end something, as the ways out of a body are
// lowered each with all that it ends. One that stands for several was written at `end`. The locals
// from `flags_start` on say whether a place holds a value.
void join_ways_out(Arena *scratch, Mir *mir, size_t flags_start, const Expr *end);
