#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/lower.h"
#include "sema/mir/mir.h"

void lower_match(Builder *b, const Expr *expr, size_t dest);
void lower_is(Builder *b, const Expr *expr, BasicBlock *no, Cleanup *outer);
void unpack(Builder *b, const Expr *stmt);
