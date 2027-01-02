#pragma once
#include "base/arena.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <stddef.h>

// What the name of a `comptime for` around a function that it makes stands for in that function.
struct MadeFor {
    const MadeFor *outer;
    const Node *loop;
    const char *name;
    // The place of the field or the variant in what the loop goes through, and its name.
    size_t nth;
    const char *part;
};

// What the loops around the function named at `name` stand for, or NULL.
const MadeFor *made_for(const Token *name);
// The name of what the loop's `name` stands for in `turns`, or NULL: the innermost.
const char *part_named(const MadeFor *turns, const char *name);
// Which turns of its loops made a function: "where `a` is `x` and `b` is `y`".
const char *turns_text(Arena *arena, const MadeFor *turns);
