#pragma once
#include "sema/borrowck/loans.h"
#include "sema/borrowck/search.h"

// Has each region outlive what the signature says that it does.
void promise(Loans *loans);
void check_signature(const Loans *loans, Search *found, Search *known);
const ClosureTie *given_ties(const Loans *loans, Search *found);
