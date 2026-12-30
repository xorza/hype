#pragma once
#include "base/arena.h"

// What no command line reaches, a file for each: one that does not hold is told, and ends the
// program.
void hold_encodings(Arena *arena);
void hold_floats(void);
void hold_interned(Arena *arena);
void hold_paths(Arena *arena);
