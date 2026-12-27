#pragma once

#include "loans.h"
#include "sema/resolve/traits.h"

void check_associated_regions(Checker *c, const Implementation *impl, const Association *assoc);
Contract body_contract(const Function *f);
void plan_regions(Loans *loans);
void join_call(Loans *loans, const Instruction *call, Lifetime **groups);
void join_erasure(Loans *loans, const Instruction *i);
void join_made(Loans *loans, const Instruction *i);
