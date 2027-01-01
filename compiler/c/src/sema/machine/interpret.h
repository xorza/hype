#pragma once
#include "sema/machine/storage.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "source/text.h"

// A step is an instruction, or this many bytes that one writes: so many steps are never hours.
enum {
    MIB = 1024 * 1024,
    STACK_BYTES = 8 * MIB,
    CONSTANT_STEPS = 100000000,
    CONSTANT_CALLS = 10000,
    CONSTANT_DEPTH = 128,
    STEP_BYTES = 64
};

typedef struct {
    enum {
        FINISHED,
        PANICKED,
        NO_EXTERNAL,
        NO_SHADER,
        INVALID_REFERENCE,
        OUT_OF_STEPS,
        CALL_LIMIT
    } status;
    const Function *function;
    const Instruction *at;
    Trap trap;
    // Of one that panicked, whether an error that left the value ended it.
    bool is_told;
    Undefined why;
    uint64_t syscall;
    Buffer message;
    const unsigned char *bytes;
} Execution;
typedef struct {
    const Function *function;
    const Word *args;
    size_t arity;
} External;
// What the program that is interpreted has of the system it runs on.
typedef struct {
    void *context;
    // Writes how the program was started into `state`, the words that `core` starts from.
    void (*start)(void *context, Storage *storage, Cells state);
    // Whether there is an answer to such a call.
    bool (*answer)(void *context, External call, Word *result);
} Externals;
Storage *constant_storage(Machine *machine);
Execution evaluate_mir(Checked *checked, const Function *entry, const Externals *externals);
