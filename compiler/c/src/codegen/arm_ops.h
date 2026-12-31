#pragma once
#include "codegen/arm.h"
#include "sema/mir/mir.h"

void arm_calculate(Arm *a, const Instruction *i);
void arm_intrinsic(Arm *a, const Instruction *i);
