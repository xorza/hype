#pragma once
#include "storage.h"

// A step is an instruction, or this many bytes that one writes: so many steps are never hours.
enum {
    STACK_BYTES = 8 * 1024 * 1024,
    CONSTANT_STEPS = 100000000,
    CONSTANT_CALLS = 10000,
    STEP_BYTES = 64
};

// What `interpret` ends with where the program panics, as an executable does, and where it does
// what no rule of the language gives a meaning.
enum { PANICKED_STATUS = 101, UNDEFINED_STATUS = 102 };

typedef struct {
    enum { FINISHED, PANICKED, NO_EXTERNAL, INVALID_REFERENCE, OUT_OF_STEPS, CALL_LIMIT } status;
    const Function *function;
    const Instruction *at;
    Trap trap;
    Undefined why;
    uint64_t syscall;
    Buffer message;
    const unsigned char *bytes;
} Execution;
Storage *constant_storage(Machine *machine);
Execution evaluate_constant(Checked *checked, const Function *entry);
