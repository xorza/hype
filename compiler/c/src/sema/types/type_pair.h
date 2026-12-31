#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/diagnostic.h"

// The names of two types that differ, `first`, which is asked for, and `second`, which stands
// there, each as a sentence has it. `note` tells the types apart where the names do not.
typedef struct {
    const char *first, *second, *note;
} TypePair;
// `problem` with what tells the types apart after its notes, where the names do not.
Problem with_pair_note(Arena *arena, Problem problem, const TypePair *pair);
TypePair type_pair(Arena *arena, const Checked *checked, Type first, Type second);
