#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"

// What a line of a panic at `call` starts with: where that is, or what the function is passed for
// its caller.
Operand panic_place(Lowering *l, const Expr *call);
// Goes on at `next` where `value` holds.
void emit_check(Lowering *l, const Expr *at, Operand value, Trap trap, BasicBlock *next);
bool lower_comparison_assertion(Lowering *l, const Expr *call);
bool lower_primitive(Lowering *l, const Expr *expr, size_t dest, Operand *args);
