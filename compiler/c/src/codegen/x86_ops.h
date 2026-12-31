#pragma once
#include "codegen/x86.h"
#include "sema/mir/mir.h"

void x86_calculate(X86 *e, const Instruction *i);
void x86_intrinsic(X86 *e, const Instruction *i);
