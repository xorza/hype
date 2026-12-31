#pragma once
#include "base/arena.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"

void prepare_frame(Function *f, Arena *arena);
bool holds_room(const Mir *mir);
void require_layouts(Function *f);
