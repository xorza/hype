#pragma once
#include "sema/machine/storage.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/text.h"

typedef struct {
    const Function *function;
    const Instruction *call;
    Cells cells;
    size_t used, remaining, segment;
    Allocation *locals;
} Frame;

typedef struct {
    Storage *storage;
    Frame *frame;
} Stack;
Cells local_cells(const Stack *stack, const Mir *mir, size_t slot);
Cells place_cells(const Stack *stack, const Mir *mir, size_t slot, const Projection *field,
                  Layout layout, AccessMode mode);
Word address_of(const Stack *stack, const Mir *mir, const Operand *of);
size_t sequence_length(const Stack *stack, const Mir *mir, const Operand *of);
Word operand_word(const Mir *mir, const Stack *stack, const Operand *op);
// The bits of a value of the type that lies there, or a fault where they are none of it.
uint64_t typed_bits(Storage *s, Cells at, Type type, size_t size);
uint64_t read_value(const Mir *mir, const Stack *stack, const Operand *op);
Text text_value(const Mir *mir, const Stack *stack, const Operand *op);
void copy_value(Cells dest, const Mir *mir, const Stack *stack, const Operand *value);
