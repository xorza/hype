#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/lower.h"
#include "sema/mir/mir.h"

Operand indexed(Builder *b, const Expr *e);
// The value or the range of `base` that `e` names, which is checked to be there.
Operand part_of(Builder *b, const Expr *e, Operand base, Operand start, Operand end);
void recheck(Builder *b, Operand target, const Expr *at);
