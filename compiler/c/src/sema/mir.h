#pragma once
#include "hir.h"

typedef struct Projection Projection;
struct Projection {
    enum { FIELD_PATH, DEREF_PATH, INDEX_PATH, RANGE_PATH } kind;
    const Member *member;
    size_t offset;
    const Projection *parent;
    size_t start, end;
    Type container;
};

typedef struct {
    Type type;
    size_t slot;
    uint64_t value;
    const Expr *literal;
    const Parameter *parameter;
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
    DEINIT,
    COPY,
    ADDRESS,
    TO_SLICE,
    ERASE_TYPE,
    CAST,
    LENGTH,
    REPEAT_VALUE,
    QUERY_LAYOUT,
    OFFSET,
    ASSEMBLE,
    CALCULATE,
    DISCRIMINANT,
    INTRINSIC,
    INVOKE,
    DESTROY,
    GOTO,
    SWITCH,
    ASSERT_VALUE,
    RET
} InstructionKind;
typedef enum {
    OVERFLOW,
    ZERO_DIVISION,
    NOT_CHAR,
    STACK_FULL,
    INDEX_BOUNDS,
    SLICE_BOUNDS,
    ALLOC_FAILED,
    UNIMPLEMENTED,
    REACHED_UNREACHABLE,
    ASSERT_FAILED,
    CHAR_EDGE
} Trap;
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
    size_t arity;
    size_t constant, method_slot;
    const VTable *table;
    Trap trap;
    uint64_t case_value;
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
    size_t *offsets, frame_size;
    Local *locals, *last;
    BasicBlock *blocks, *end;
};
Operand pointed_to(Arena *arena, Operand base);
Operand project(Arena *arena, Operand base, const Member *field);
size_t add_local(Arena *arena, Mir *m, Type type, const char *name);
void append_block(Mir *mir, BasicBlock *block);
void append_instruction(BasicBlock *block, Instruction *i);
size_t stride_of(const Projection *field);
size_t field_count(const Expr *e);
size_t field_start(const Expr *e);
size_t field_offset(Type type, size_t index);
size_t input_count(const Instruction *i);
Operand input_at(const Instruction *i, size_t index);
size_t layout_value(const Instruction *i);
Type written_type(const Instruction *i);
size_t offset_of(const Mir *mir, size_t slot, const Projection *field);
void lower_body(Checked *checked, Function *f);
void lower(Checked *checked, Function *first);
bool lower_operator(Checked *checked, Mir *mir, Instruction *call);
void instantiate_body(Checked *checked, Function *f);
void check_flow(Function *f, Arena *arena);
const char *trap_message(Trap trap);
void specialize(Checked *checked);
void check_loans(Function *f, Arena *arena);
void dump_mir(const Checked *checked, Buffer *out);
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap);
int interpret(const Checked *checked, Buffer *diagnostics);
