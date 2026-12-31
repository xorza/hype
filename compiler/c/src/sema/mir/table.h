#pragma once
#include "sema/mir/mir.h"
#include "sema/program/checked.h"

VTable *prepare_table(Checked *checked, const Function *caller, Instruction *i);
