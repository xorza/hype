#pragma once
#include "storage.h"

typedef struct {
    const Function *function;
    const Instruction *call;
    size_t base;
    Allocation *locals;
} Frame;

typedef struct {
    Storage *storage;
    Frame *frame;
} Stack;
Cells local_cells(const Stack *stack, const Mir *mir, size_t slot);
Cells place_cells(const Stack *stack, const Mir *mir, size_t slot, const Projection *field,
                  Layout layout, AccessMode mode);
Word address_of(const Stack *stack, const Mir *mir, Operand of);
size_t sequence_length(const Stack *stack, const Mir *mir, Operand of);
Word operand_word(const Mir *mir, const Stack *stack, Operand op);
uint64_t read_value(const Mir *mir, const Stack *stack, Operand op);
Text text_value(const Mir *mir, const Stack *stack, Operand op);
void copy_value(Cells dest, const Mir *mir, const Stack *stack, Operand value);
