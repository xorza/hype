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

// One step of a path from a local to a part of what it leads to.
struct Projection {
    enum { FIELD_PATH, BYTE_PATH, DEREF_PATH, INDEX_PATH, RANGE_PATH } kind;
    const Projection *parent;
    // Of what the step goes into.
    Type container;
    union {
        const Member *member;
        // Of a `BYTE_PATH`.
        size_t offset;
        // The locals with the positions: an `INDEX_PATH` has a start alone.
        struct {
            size_t start, end;
        } range;
    } step;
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
    // A `&` to the forms of a shader.
    SHADER_REF,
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
    // That its first operand holds. In a function marked `@panics_at_caller` the second, a text, is
    // what failed, which is told with the line that the function is passed.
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
    // Whether it is an operation on what a `with` of the body put in force, which was held to
    // answer there.
    bool is_answered;
    // What one that is not direct is declared as.
    Function *callee;
    size_t method_slot;
} Invocation;
typedef enum { CAST_SAME_BYTES, CAST_TO_POINTER, CAST_TO_ADDRESS, CAST_FROM_ADDRESS } CastKind;
struct Instruction {
    InstructionKind kind;
    // What the source has here, by which an error or a panic names the place. What is done is told
    // by the rest.
    const Expr *at;
    size_t dest;
    const Projection *field;
    // Of what is written, or of what a `DESTROY` ends.
    Type type;
    Operand *args;
    size_t arg_count;
    Instruction *next;
    BasicBlock *target;
    union {
        // Of a `CALCULATE`.
        Tag op;
        // Of an `INTRINSIC`, and what one of `FITS` asks for.
        struct {
            Builtin op;
            const Type *target;
        } builtin;
        // Of an `ADDRESS`.
        struct {
            // What is lent, as the source writes it. Where the operand has no slot it is a constant
            // instead, whose data begins at `start`.
            const Expr *of;
            size_t start;
            // Whether a match holds its subject by it, which keeps the path there unchanged.
            bool is_matched;
            // Whether it is a `&mut` that lends as `&` until the call it is given to.
            bool is_reserved;
        } address;
        // Of an `ERASE_TYPE`: the value that is given away, where that is not a reference.
        struct {
            const Expr *owned;
            const VTable *table;
        } erased;
        // Of an `UPCAST_TYPE`: where in its table the word stands that leads to the other.
        size_t link;
        // Of an `ASSEMBLE`, where that makes an enum.
        const Variant *variant;
        Function *function;
        // Of an `OFFSET`: one of `PTR_ADD`, `PTR_SUB` and `PTR_DISTANCE`.
        Intrinsic step;
        CastKind cast;
        // The word of a table that has the layout, and of a `QUERY_LAYOUT` the type.
        struct {
            size_t word;
            const Type *of;
        } measured;
        // Of a `DESTROY`: what ends the value, if the source has it.
        const Expr *end;
        Invocation call;
        Switch branch;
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
Operand number_operand(Type type, uint64_t value);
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
// What an instruction writes that does not state its type.
Type written_type(const Instruction *i);
// What an `EXACT`, a `WRAPPING` or a `FITS` converts to.
Type converted_to(const Instruction *i);
// The first of the members that an `ASSEMBLE` writes.
size_t first_member(const Instruction *i);
// The count of the operands and the type are stated where the kind and the operands do not tell
// them.
Instruction *make_instruction(Arena *arena, BasicBlock *block, Instruction value);
// Ends `block` by going to a case whose value `key` has, and else to `other`.
void make_switch(Arena *arena, BasicBlock *block, Operand key, const SwitchCase *cases,
                 size_t count, BasicBlock *other);
size_t layout_value(const Instruction *i);
typedef struct {
    enum { FIXED_LAYOUT, SLICE_SIZE, TABLE_LAYOUT } kind;
    size_t bytes;
} LayoutQuery;
void measure_pointee(Instruction *i);
LayoutQuery value_layout(const Instruction *i);
static inline size_t member_offset(const Projection *p) {
    return p->kind == FIELD_PATH ? p->step.member->offset : p->step.offset;
}
const char *trap_message(Trap trap);
// The relocations of a program, by their offsets.
typedef struct {
    Relocation *items;
    size_t count;
} Links;
void write_location(Buffer *out, const Function *f, Span at);
// Whether a function marked `@panics_at_caller` has its caller's line named where it fails so: what
// it holds its caller to, and not what its own arithmetic does.
bool of_caller(Trap trap);
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap);
