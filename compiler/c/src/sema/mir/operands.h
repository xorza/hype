#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"

typedef struct {
    // The last that is not inert: what is read before it is copied.
    const Expr *until;
    // One that is given away where nothing of what is emitted for the call would tell of it.
    const Expr *aside;
    // Whether one is lent in two phases, and of a place that is put off.
    bool reserved, late;
} Evaluation;
Evaluation evaluation(const Expr *first);
Operand capture(Lowering *l, const Expr *e, Evaluation *plan);
Operand operand(Lowering *l, const Expr *e);
// That of a place that is not lent late.
Operand place_operand(Lowering *l, const Expr *e);
// An operand that reads through no loan, so the place that is written may be the one lent.
Operand operand_apart(Lowering *l, const Expr *e);
Operand named_data(Lowering *l, const Expr *e);
// Whether evaluating the expression writes to no place.
bool inert(const Expr *e);
// What the place `e` is in, by whatever leads there.
const Binding *assigned_binding(const Expr *e);
// What the place `e` is in, where no index leads there.
const Binding *place_binding(const Expr *e);
bool behind_loan(const Lowering *l, const Expr *e);
// Whether what writes the value reads through a loan made in this body, which may be of the place
// the value is written to.
bool reads_loan(const Lowering *l, const Expr *e);
