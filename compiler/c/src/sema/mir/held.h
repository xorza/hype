#pragma once
#include "base/arena.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/frame.h"

typedef struct HeldLocal HeldLocal;
struct HeldLocal {
    size_t slot;
    HeldLocal *next;
};

typedef enum { NOT_LENT, LENT_AT_WAIT, ADDRESS_TAKEN } Lending;
typedef struct {
    HeldLocal **at;
    // Of each local that is held at a wait, a bit for each wait.
    uint64_t **waits_of;
    Lending *lent;
    uint64_t **together;
} Held;

bool leaves_local(Operand arg);
bool is_wait(const Instruction *call);
Type wait_parameter(const Instruction *call, size_t index);
Held held_over_waits(Arena *scratch, const Function *f);
bool held_together(const Held *held, const RunFrame *run, size_t a, size_t b);
bool held_during(const Held *held, const RunFrame *run, size_t slot, size_t wait);
