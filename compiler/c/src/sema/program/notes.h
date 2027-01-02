#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "syntax/token.h"

void note_instance(const Function *f, size_t first);
// Keeps the problems of the file of `f` from `first` on as those of a declaration, which no
// instance that needs it is noted in. Nothing for an instance.
// Says of each error of `f` after `first` others that a loop makes the function, where one does.
void note_made(const Function *f, size_t first);
void note_declaration(const Function *f, size_t first);
Note *call_chain(Arena *arena, const Function *f, size_t first, size_t *count);
