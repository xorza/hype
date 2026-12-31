#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"

void lower_match(Lowering *l, const Expr *expr, size_t dest);
void lower_is(Lowering *l, const Expr *expr, BasicBlock *no, Cleanup *outer);
void unpack(Lowering *l, const Expr *stmt);
