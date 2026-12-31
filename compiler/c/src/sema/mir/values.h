#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"
#include "sema/program/ty.h"

void lower_binary(Lowering *l, const Expr *expr, size_t dest);
void lower_unary(Lowering *l, const Expr *expr, size_t dest);
void lower_length(Lowering *l, const Expr *expr, size_t dest);
// A value that is of another type as it stands.
void lower_cast(Lowering *l, const Expr *expr, size_t dest);
void lower_parts(Lowering *l, const Expr *expr, size_t dest);
void lower_borrow(Lowering *l, const Expr *expr, size_t dest);
// Lends `of`, which `borrow` lends in the source, as `type`.
Operand lend_place(Lowering *l, const Expr *borrow, Type type, Operand of);
