#pragma once
#include "sema/drive/check.h"

// What is around the place being checked in its function, or its closure, and what a jump would
// leave.
struct LoopFrame {
    enum { RUNS, UNROLLED, DEFERRED } kind;
    // Whether a `break` leaves it, of one that runs.
    bool breaks;
    LoopFrame *outer;
};

// Whether a call that a `defer` runs later is around the place, which no jump leaves.
bool in_deferred(const Checker *c);
// Whether the place is in a turn of a `comptime for`. A name for a type is no turn.
bool in_turn(const Checker *c);
