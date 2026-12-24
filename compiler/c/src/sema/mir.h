#pragma once
#include "hir.h"

typedef struct {
    Type type;
    size_t slot;
    uint64_t value;
    const Expr *use;
} Operand;

typedef struct Local Local;
struct Local {
    Type type;
    const char *name;
    size_t slot;
    Local *next;
};

typedef enum { LIVE, DEAD, COPY, CALCULATE, INTRINSIC, INVOKE, GOTO, SWITCH, RET } InstructionKind;
typedef struct Instruction Instruction;
typedef struct BasicBlock BasicBlock;
struct Instruction {
    InstructionKind kind;
    const Expr *at;
    size_t dest;
    Operand left, right, third;
    Tag op;
    Function *callee;
    Operand *args;
    BasicBlock *target, *other;
    Instruction *next;
};
struct BasicBlock {
    size_t id;
    Instruction *first, *last;
    BasicBlock *next;
};
struct Mir {
    size_t count, block_count;
    bool has_moves;
    Local *locals, *last;
    BasicBlock *blocks, *end;
};
void lower(Checked *checked);
bool check_moves(const Checked *checked);
void dump_mir(const Checked *checked, Buffer *out);
typedef enum { OVERFLOW, ZERO_DIVISION, NOT_CHAR, STACK_FULL } Trap;
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap);
int interpret(const Function *entry, Buffer *diagnostics);
