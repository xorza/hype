#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"

bool lower_comparison_assertion(Lowering *l, const Expr *call);
bool lower_primitive(Lowering *l, const Expr *expr, size_t dest, Operand *args);
