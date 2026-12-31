#pragma once
#include "sema/borrowck/loans.h"
#include "sema/borrowck/search.h"

const ClosureUse *check_withs(const Loans *loans, Search *search);
