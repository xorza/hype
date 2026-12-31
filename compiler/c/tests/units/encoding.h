#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/value/builtin.h"
#include "source/text.h"
#include "syntax/node.h"

// A test calls what encodes an instruction. `IS` compares what it wrote with bytes written down
// from an assembler, and empties the buffer.
#define IS(out, code)                                                                              \
    is((out), __FILE__, __LINE__, (Text){.data = (code), .length = sizeof(code) - 1})
void is(Buffer *out, const char *file, int line, Text expected);

// Slots of the function that is encoded for: one as far below the frame as the immediate of an
// Arm64 `sub` reaches, and one a byte further.
enum { NEAR = 0, FAR = 1, FRAME_SIZE = 8192 };

typedef struct {
    Instruction instruction;
    Expr expr;
    Type to;
    Operand args[3];
} Tested;
// An operator of two constants of a type. Of the kind INTRINSIC, what it checks clears a register
// where it fails, as in a conversion that may.
void tested_operator(Tested *t, InstructionKind kind, Tag op, const char *type);
void tested_builtin(Tested *t, Builtin op, const char *from, const char *to);
Operand constant(const char *type, uint64_t value);
// Three arrays of 1024 bytes.
Type tested_numbers(Arena *arena);

// What a function is made of, with what it reads in NEAR and FAR and nowhere to put the result.
typedef struct {
    Instruction add, subtract, distance;
    // Of an enum of two variants whose first or last holds a value, and of one of 66 whose first
    // does.
    Instruction first_of_two, last_of_two, first_of_many;
    Instruction upcast, address, copy, same_text, select;
    // Of a `f64` that is declared and a `u32` that is not, and of the fifth word of a table.
    Instruction external, method;
} Samples;
// A program that starts with `runtime`, which is what a system or an allocation calls too.
const Checked *checked_with(Arena *arena, Function *runtime);

void hold_arm(Buffer *code, const Function *function, const Samples *samples);
void hold_x86(Buffer *code, const Function *function, const Samples *samples);
