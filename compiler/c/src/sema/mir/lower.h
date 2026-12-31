#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/mir/scopes.h"
#include "sema/program/checked.h"

// Writes the value of `expr` to `dest`, or to nothing that asks for it where that is `SIZE_MAX`.
void into(Lowering *l, const Expr *expr, size_t dest);
void lower_body(Checked *checked, Function *f, Arena *storage);
void lower(Checked *checked, Function *first);
