#pragma once
#include "mir.h"

enum {
    STACK_BYTES = 8 * 1024 * 1024,
    FIRST_ADDRESS = 8,
    CONSTANT_STEPS = 100000000,
    CONSTANT_CALLS = 10000
};

typedef struct {
    enum { FINISHED, PANICKED, NO_EXTERNAL, INVALID_REFERENCE, OUT_OF_STEPS, CALL_LIMIT } status;
    const Function *function;
    const Instruction *at;
    Trap trap;
    const unsigned char *bytes;
} Execution;
Execution evaluate_constant(Checked *checked, const Function *entry);
