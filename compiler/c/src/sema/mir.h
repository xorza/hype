#pragma once
#include "hir.h"

typedef struct Projection Projection;
struct Projection {
    const Member *member;
    size_t offset;
    const Projection *parent;
};

typedef struct {
    Type type;
    size_t slot;
    uint64_t value;
    const Expr *use;
    bool moving;
    const Projection *field;
} Operand;

typedef struct Local Local;
struct Local {
    Type type;
    const char *name;
    size_t slot;
    Local *next;
};

typedef enum {
    LIVE,
    DEAD,
    COPY,
    ASSEMBLE,
    CALCULATE,
    INTRINSIC,
    INVOKE,
    DESTROY,
    GOTO,
    SWITCH,
    RET
} InstructionKind;
typedef struct Instruction Instruction;
typedef struct BasicBlock BasicBlock;
struct Instruction {
    InstructionKind kind;
    const Expr *at;
    size_t dest;
    const Projection *field;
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
    size_t *offsets, word_count;
    Local *locals, *last;
    BasicBlock *blocks, *end;
};
Operand project(Arena *arena, Operand base, const Member *field);
size_t add_local(Arena *arena, Mir *m, Type type, const char *name);
void append_block(Mir *mir, BasicBlock *block);
void append_instruction(BasicBlock *block, Instruction *i);
size_t input_count(const Instruction *i);
Operand input_at(const Instruction *i, size_t index);
size_t word_at(const Mir *mir, size_t slot, const Projection *field);
void lower(Checked *checked);
bool check_moves(const Checked *checked);
void dump_mir(const Checked *checked, Buffer *out);
typedef enum { OVERFLOW, ZERO_DIVISION, NOT_CHAR, STACK_FULL } Trap;
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap);
int interpret(const Function *entry, Buffer *diagnostics);
