#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/mir/scopes.h"
#include "sema/program/ty.h"

// A place that a call the compiler wrote lends, `index_mut` or that of a `Box`, is lent last: what
// is written after it may use what it is lent from, as it may with a slice.
typedef struct Position Position;
typedef struct {
    const Expr *place;
    // What the innermost of the calls lends from, and where that is.
    const Expr *from;
    Operand base;
    // The positions on the way, in the order written.
    const Position *positions;
    // Whether code that ran since `base` was found may have changed it.
    bool base_old;
    // Whether it may be reached twice, as each position that a call takes is copied.
    bool repeatable;
} LatePlace;
bool late_place(const Expr *e);
// What the call lends from, if the compiler wrote it to lend a place as `&mut`.
const Expr *lent_from(const Expr *call);
// Evaluates every part of a late place, and lends nothing yet.
LatePlace put_off(Lowering *l, const Expr *e);
// Makes the calls that lend it, as `MUT_REF` or as `SHARED_REF`. `old` where code ran since it was
// put off.
Operand reach_place(Lowering *l, const LatePlace *late, TypeKind kind, bool old);
// Whether what `from` names, a part of that or what that is a part of is used in `value`.
bool used_in(Lowering *l, const Expr *from, const Expr *value);
