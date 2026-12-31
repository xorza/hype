#pragma once
#include "codegen/image.h"
#include "sema/mir/mir.h"

void x86_calculate(Emitter *e, const Instruction *i);
void x86_intrinsic(Emitter *e, const Instruction *i);
