#pragma once
#include "lower.h"
#include "mir.h"
#include "sema/hir/hir.h"

bool lower_comparison_assertion(Builder *b, const Expr *call);
bool lower_primitive(Builder *b, const Expr *expr, size_t dest, Operand *args);
