#pragma once
#include "loans.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/regions.h"

bool holds_parameter(Type type, const Parameter *parameter);
bool handed_parameter(const Function *f, const Parameter *parameter);
void assume_contract(Loans *loans, Contract contract);
Tie source_tie(const Binding *source, Type declared, Type type, size_t position, RegionInfo result);
void constrain_call(Loans *loans, const Instruction *call);
