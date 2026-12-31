#pragma once
#include "sema/hir/hir.h"
#include "sema/resolve/checker.h"

void record_match(Checker *c, Expr *expr);
// Whether every type in the body is known. One that is not whole has no match taken apart into its
// cases, and is not lowered.
bool check_coverage(Checker *c);
