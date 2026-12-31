#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/source.h"
#include "syntax/node.h"

// How a place is reached, or that a value is in none.
typedef struct {
    enum {
        NO_PLACE,
        // A binding, or a part of one or of a value in none: the body's own to give away.
        OWNED,
        // A binding of an arm, in the arm's guard.
        GUARDED,
        // A binding that the closure being checked captures and does not own.
        CAPTURED,
        BEHIND_REFERENCE,
        BEHIND_POINTER,
        // A value of an array or a slice, which is given away whole.
        INDEXED
    } kind;
    // Of `GUARDED` and `CAPTURED`.
    const Binding *binding;
} PlaceReach;
PlaceReach reach_of(const Checker *c, const Expr *place);
// The value of `place`, which is not copied, is taken: tells, and gives true, where a guard reads
// it or the closure does not own it.
bool cannot_take(Checker *c, const Expr *place, PlaceReach reach);
// Tells at `at` that a pattern binds a part of the type `type`, which is not copied, of a place.
void refuse_bound(Checker *c, Span at, Type type, PlaceReach reach);
// Notes that what is taken at `site` leaves a value of `owner`, whose `destroy` runs, without it.
void moved_part(Checker *c, const Node *site, Type owner);
typedef enum { ASSIGN_VALUE, BORROW_VALUE, RUN_CLOSURE } Change;
void changeable(Checker *c, Expr *place, Change change);
// Tells at `at` where what `holder` or a part of it, a `&mut`, leads to is lent as `&mut`, and a
// `&` stands on the way.
void lent_through(Checker *c, Expr *holder, const Node *at);

// Says that a value of `type`, a slice or a `Str`, is only lent.
void lent_alone(Checker *c, const Node *n, Type type);
Expr *borrow(Checker *c, const Node *n, Expr *place, TypeKind kind);
// Tells that the `dyn` that `object` is has no value of its own to give away at `at`.
void dyn_value(Checker *c, const Node *at, Type object);
Expr *deref(Checker *c, const Node *n, Expr *value);
Expr *box_get(Checker *c, const Node *n, Expr *box);
Expr *through_boxes(Checker *c, Expr *value);
// What a field named of `value` is a field of: behind each reference and each `Box`.
Expr *owner_of_fields(Checker *c, Expr *value);
Expr *auto_deref(Checker *c, Expr *value);
Expr *given(Checker *c, Expr *value, Type want, Expect expect);
