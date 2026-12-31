#pragma once
#include "sema/mir/mir.h"
#include "sema/program/checked.h"

void operator_method_body(Checked *checked, Function *f);
bool lower_operator(Checked *checked, Mir *mir, Instruction *call);
