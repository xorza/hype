#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"

void prepare_frame(Function *f, Arena *arena);
// Checks what `f` moves and lends, and decides what it drops: once for a generic function, whose
// instances drop what it does.
void check_mir(Checked *checked, Function *f);
void finalize_mir(Checked *checked, Function *f, Arena *storage);
