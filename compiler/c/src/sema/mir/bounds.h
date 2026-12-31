#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"

Operand indexed(Lowering *l, const Expr *e);
// The value or the range of `base` that `e` names, which is checked to be there.
Operand part_of(Lowering *l, const Expr *e, Operand base, Operand start, Operand end);
void recheck(Lowering *l, Operand target, const Expr *at);
