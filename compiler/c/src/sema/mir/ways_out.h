#pragma once
#include "base/arena.h"
#include "sema/mir/mir.h"
#include <stddef.h>

// Leaves one of each kind of the blocks that only end something, as the ways out of a body are
// lowered each with all that it ends. The locals from `flags_start` on say whether a place holds a
// value. What the body keeps lies in `arena`.
void join_ways_out(Arena *arena, Arena *scratch, Mir *mir, size_t flags_start);
