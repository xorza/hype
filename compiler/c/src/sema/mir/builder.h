#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"

// Writes the MIR of a function, one block after another.
typedef struct {
    // Where the MIR lies, which may go before the program does.
    Arena *storage;
    Checked *checked;
    Mir *mir;
    // The one that is written, until its last instruction is.
    BasicBlock *block;
    // Where an instruction stands that names no place of its own.
    const Expr *at;
} Builder;
BasicBlock *fresh(Builder *b);
void place(Builder *b, BasicBlock *block);
void emit(Builder *b, Instruction value);
void emit_switch(Builder *b, Operand key, const SwitchCase *cases, size_t count, BasicBlock *other);
// Goes to `yes` where `key` has the value `value`, and else to `no`.
void branch(Builder *b, Operand key, uint64_t value, BasicBlock *yes, BasicBlock *no);
void jump(Builder *b, BasicBlock *to);
// A local of its own that lives as long as the function runs.
Operand temporary(Builder *b, Type type);
Operand *one_argument(Builder *b, Operand value);
void emit_copy(Builder *b, Operand dest, Operand source);
void emit_loan(Builder *b, Operand dest, Operand source);
void emit_call(Builder *b, Function *callee, Operand *args, size_t dest, BasicBlock *next);
void emit_end(Builder *b, Operand value, BasicBlock *next);
