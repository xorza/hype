#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"

void conditional(Lowering *l, const Expr *test, BasicBlock *no, Cleanup *outer);
void lower_if(Lowering *l, const Expr *expr, size_t dest);
// An operator, or a test, which may bind names.
void lower_test(Lowering *l, const Expr *expr, size_t dest);
