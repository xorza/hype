#pragma once
#include "sema/borrowck/loans.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"

// Holds what each impl gives for an associated type to the bounds of it that write a reference.
void check_associated_regions(const Checked *checked);
Contract body_contract(const Function *f);
void plan_regions(Loans *loans);
void join_call(Loans *loans, const Instruction *call, Lifetime **groups);
void join_erasure(Loans *loans, const Instruction *i);
void join_made(Loans *loans, const Instruction *i);
