#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"

Operand *call_arguments(Lowering *l, const Expr *arg, size_t arity, Intrinsic op);
void lower_call(Lowering *l, const Expr *expr, size_t dest);
// Calls `callee` where the source has `call`.
void call_item(Lowering *l, const Expr *call, Function *callee, Operand *args, size_t arity,
               size_t dest);
void lower_builtin(Lowering *l, const Expr *expr, size_t dest);
