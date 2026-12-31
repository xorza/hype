#pragma once
#include "sema/borrowck/loans.h"
#include "sema/mir/mir.h"
#include "syntax/node.h"

void check_access(Loans *loans);
// That what the ADDRESS `loan` lends ends at `at`, with what outlives it.
void ended_value(const Loans *loans, const Instruction *loan, Escape escape, const Node *at);
