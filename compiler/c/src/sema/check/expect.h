#pragma once
#include "sema/program/ty.h"
#include <stdbool.h>

// How the place of an expression takes its value. The result of a function takes one out of a place
// with no `.move()`, and what is discarded is no value.
typedef enum { GIVEN, PLACE, RETURNED, DISCARD } Use;
// What is known of the place. One that is told of as wrong states nothing, and what an expression
// there lacks is not told again: what it is made of still is. An argument is unstated where the
// wrong place of its call may have stated its type: a closure there is one all the same.
typedef enum { SOUND, MISPLACED, UNSTATED } PlaceState;
// What the place that an expression is written in takes.
typedef struct {
    // Unknown where it states no type.
    Type want;
    Use use;
    PlaceState state;
    // Of what a `Box` is made of, where the box is stated to be one of a `fn`: a closure is taken
    // as that is, and is a value of its own type.
    const Type *boxed_fn;
    // Of what a `?`, an `else` or a `catch` takes apart, the place that what it holds goes to: a
    // call that gives a `Box` in it reads there whether that is one of a `fn`.
    const Type *holds;
} Expect;

static inline Expect expects(Type want, Use use) {
    return (Expect){.want = want, .use = use};
}
static inline Expect wrong_place(Use use) {
    return (Expect){.want = unknown_type(), .use = use, .state = MISPLACED};
}
// Of a part of what is written where `whole` is taken: nothing is known of its place either where
// that one is wrong.
static inline Expect of_part(Expect whole, Type want, Use use) {
    const PlaceState state = whole.state == SOUND ? SOUND : MISPLACED;
    return (Expect){.want = want, .use = use, .state = state};
}
