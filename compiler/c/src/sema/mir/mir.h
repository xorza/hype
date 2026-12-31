#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include "syntax/node.h"

typedef struct Projection Projection;
typedef struct Local Local;
typedef struct Instruction Instruction;
typedef struct BasicBlock BasicBlock;
typedef struct Mir Mir;

struct Projection {
    enum { FIELD_PATH, BYTE_PATH, DEREF_PATH, INDEX_PATH, RANGE_PATH } kind;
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
    enum { PLAIN_OPERAND, TEXT_OPERAND, PARAMETER_OPERAND } kind;
    bool moving;
    union {
        const Expr *use;
        const Text *text;
        const Parameter *parameter;
    } source;
    const Projection *field;
} Operand;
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
    FUNCTION_REF,
    ADDRESS,
    TO_SLICE,
    MAKE_SLICE,
    ERASE_TYPE,
    UPCAST_TYPE,
    CAST,
    LENGTH,
    REPEAT_VALUE,
    QUERY_LAYOUT,
    DYNAMIC_LAYOUT,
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
    FINISH_PANIC,
    CHAR_EDGE
} Trap;
typedef struct {
    uint64_t value;
    BasicBlock *target;
} SwitchCase;
// To the case whose value the operand has, and else to `other`.
typedef struct {
    SwitchCase *cases;
    size_t count;
    BasicBlock *other;
} Switch;
typedef enum {
    // The function that it names.
    CALL_DIRECT,
    // What the table of a `dyn` holds at a slot: a method, or what ends the value.
    CALL_METHOD,
    // An `fn`, whose table holds the function, and an `extern fn` by its address. Each is the first
    // operand itself, before the arguments.
    CALL_VALUE,
    CALL_ADDRESS
} CallKind;
typedef struct {
    CallKind kind;
    // What one that is not direct is declared as.
    Function *callee;
    size_t method_slot;
} Invocation;
struct Instruction {
    InstructionKind kind;
    // An ADDRESS a match holds its subject by keeps the path to it unchanged.
    bool matched;
    const Expr *at;
    size_t dest;
    const Projection *field;
    Operand *args;
    size_t arg_count;
    Instruction *next;
    BasicBlock *target;
    union {
        Tag op;
        Invocation call;
        Switch branch;
        size_t constant;
        const VTable *table;
        Trap trap;
    } data;
};
static inline bool call_by_table(const Instruction *i) {
    return i->data.call.kind == CALL_METHOD || i->data.call.kind == CALL_VALUE;
}
static inline bool call_by_value(const Instruction *i) {
    return i->data.call.kind == CALL_VALUE || i->data.call.kind == CALL_ADDRESS;
}
// Each block that the end of one may go on to, of a `SWITCH` its cases' and then the other one.
size_t successor_count(const Instruction *end);
BasicBlock *successor(const Instruction *end, size_t nth);
struct BasicBlock {
    size_t id;
    Instruction *first, *last;
    BasicBlock *next;
};
struct Mir {
    size_t count, block_count;
    // It `is_checked` where what it moves and lends was, and what it drops is decided.
    bool has_moves, constant_ready, is_checked;
    Mir *all_branches;
    const Function *preparing;
    struct RunFrame *run;
    size_t *offsets, frame_size;
    Layout *layouts;
    Local *locals, *last;
    BasicBlock *blocks, *end;
};
Operand pointed_to(Arena *arena, Operand base);
Operand project(Arena *arena, Operand base, const Member *field);
size_t add_local(Arena *arena, Mir *m, Type type, const char *name);
void append_block(Mir *mir, BasicBlock *block);
void append_instruction(BasicBlock *block, Instruction *i);
bool through_reference(const Projection *field);
size_t stride_of(const Projection *field);
size_t field_count(const Expr *e);
size_t field_start(const Expr *e);
size_t field_offset(Type type, size_t index);
size_t operand_count(const Instruction *i);
// The count of what each of its kind is made of need not be stated.
Instruction *make_instruction(Arena *arena, BasicBlock *block, Instruction value);
// Ends `block` by going to a case whose value `key` has, and else to `other`.
Instruction *make_switch(Arena *arena, BasicBlock *block, Operand key, const SwitchCase *cases,
                         size_t count, BasicBlock *other);
size_t layout_value(const Instruction *i);
typedef struct {
    enum { FIXED_LAYOUT, SLICE_SIZE, TABLE_LAYOUT } kind;
    size_t bytes;
} LayoutQuery;
void measure_pointee(Instruction *i);
LayoutQuery value_layout(const Instruction *i);
Type written_type(const Instruction *i);
static inline size_t member_offset(const Projection *p) {
    return p->kind == FIELD_PATH ? p->member->offset : p->offset;
}
const char *trap_message(Trap trap);
// The relocations of a program, by their offsets.
typedef struct {
    Relocation *items;
    size_t count;
} Links;
void write_location(Buffer *out, const Function *f, const Expr *at);
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap);
