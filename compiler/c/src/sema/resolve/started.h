#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/resolve/checker.h"

// Holds `f`, which `marker` says that a dispatch starts, to what one may, or tells that what has
// the marker is no function, where `f` is NULL.
void hold_started(Checker *c, Function *f, const Constant *marker);
// What is told of a call of `f`, which a dispatch starts.
const char *calls_started(Arena *arena, const Function *f);
