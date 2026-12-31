#pragma once
#include "base/arena.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "sema/types/layout.h"
#include "target/platform.h"

typedef enum { TO_REGISTERS, FROM_REGISTERS } Transfer;

typedef struct {
    size_t offset;
    unsigned index;
    enum { C_INTEGER, C_FLOAT } kind;
    size_t width;
} CRegister;

// Register arguments have scratch slots so a copy cannot overwrite a live argument. `copy` is where
// one passed by its address lies, and a result that is given so and goes nowhere.
typedef struct {
    size_t offset, size;
    bool in_registers, by_address;
    size_t copy;
} CArgument;

typedef struct {
    CArgument *args;
    size_t count;
    CArgument result;
    // x0..x7, v0..v7 and the hidden address in x8 are the largest set on any target.
    CRegister inputs[17], outputs[4];
    size_t input_count, output_count, frame_size;
    unsigned floats;
} CCall;

static inline bool indirect(Type type) {
    return record_if_any(type) || type.kind == ARRAY_TYPE || layout_of(type).size > 8;
}

// Whether a function that C calls returns such a value in one integer register, all of whose bits
// are the value's: Apple's caller counts on those above a narrow one.
static inline bool fills_register(Type type) {
    return !indirect(type) && type.kind != FLOAT;
}

CCall c_call(Arena *arena, Target target, const Function *f, const Operand *args, size_t count);
// Of a `foreign_call`.
CCall foreign_layout(Arena *arena, Target target, const Instruction *i);

static inline const Operand *foreign_arguments(const Instruction *i) {
    return i->data.call.kind == CALL_ADDRESS ? i->args + 1 : i->args;
}
static inline bool foreign_call(const Instruction *i) {
    const Function *f = i->data.call.callee;
    return i->data.call.kind == CALL_ADDRESS ||
           (i->data.call.kind == CALL_DIRECT &&
            (c_function(f) || (!f->mir && f->intrinsic == NO_INTRINSIC)));
}
