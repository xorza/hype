#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"

Function *named_method(Function *list, const char *name);
Function *method_of(const Trait *trait, const char *name);
Function *resolve_method(Arena *arena, Function *instance);
