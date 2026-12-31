#pragma once
#include "sema/borrowck/loans.h"

void check_signature(Loans *loans);
const ClosureTie *given_ties(Loans *loans);
