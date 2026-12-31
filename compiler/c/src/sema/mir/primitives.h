#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/lower.h"
#include "sema/mir/mir.h"

bool lower_comparison_assertion(Builder *b, const Expr *call);
bool lower_primitive(Builder *b, const Expr *expr, size_t dest, Operand *args);
