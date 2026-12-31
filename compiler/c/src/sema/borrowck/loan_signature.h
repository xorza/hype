#pragma once
#include "base/arena.h"
#include "loans.h"

void check_signature(Loans *loans);
const ClosureTie *given_ties(Loans *loans, Arena *scratch);
