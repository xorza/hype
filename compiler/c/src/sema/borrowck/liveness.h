#pragma once
#include "sema/borrowck/loans.h"
#include "sema/mir/paths.h"

void liveness(Loans *loans, const Drop *drops);
