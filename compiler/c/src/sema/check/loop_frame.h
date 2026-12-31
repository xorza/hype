#pragma once

typedef struct LoopFrame LoopFrame;
// What is around the place being checked in its function, or its closure, and what a jump would
// leave.
struct LoopFrame {
    enum { RUNS, UNROLLED, DEFERRED } kind;
    // Whether a `break` leaves it, of one that runs.
    bool breaks;
    LoopFrame *outer;
};
