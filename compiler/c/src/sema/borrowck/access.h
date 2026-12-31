#pragma once
#include "sema/borrowck/loans.h"
#include "sema/borrowck/search.h"
#include "sema/mir/mir.h"
#include "syntax/node.h"

void check_access(const Loans *loans, Search *found);
// That what the ADDRESS `loan` lends ends at `at`, with what outlives it.
void ended_value(const Loans *loans, const Instruction *loan, Escape escape, const Node *at);
