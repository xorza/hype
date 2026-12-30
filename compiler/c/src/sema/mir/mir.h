#pragma once
#include "sema/hir/hir.h"

typedef struct Projection Projection;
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
        const Expr *literal;
        const Parameter *parameter;
    } source;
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
typedef struct Instruction Instruction;
typedef struct BasicBlock BasicBlock;
typedef struct SwitchCase SwitchCase;
struct SwitchCase {
    uint64_t value;
    BasicBlock *target;
    SwitchCase *next;
};
typedef struct {
    Function *callee;
    const Function *contract;
    size_t arity, method_slot;
} Invocation;
typedef struct {
    uint64_t value;
    SwitchCase *more;
    BasicBlock *other;
} Branch;
struct Instruction {
    InstructionKind kind;
    // An ADDRESS a match holds its subject by keeps the path to it unchanged.
    bool matched;
    const Expr *at;
    size_t dest;
    const Projection *field;
    Operand *args;
    Instruction *next;
    BasicBlock *target;
    union {
        Tag op;
        Invocation *call;
        Branch *branch;
        size_t constant;
        const VTable *table;
        Trap trap;
    } data;
};
static inline bool calls_address(const Instruction *i) {
    return i->at && i->at->kind == CALL_FN && i->args[0].type.kind == EXTERN_FUNCTION;
}
static inline bool indirect_call(const Instruction *i) {
    return i->data.call->method_slot || calls_address(i);
}
static inline BasicBlock *other_target(const Instruction *i) {
    return i->kind == SWITCH ? i->data.branch->other : NULL;
}
static inline const SwitchCase *more_cases(const Instruction *i) {
    return i->kind == SWITCH ? i->data.branch->more : NULL;
}
SwitchCase first_case(const Instruction *i);
struct BasicBlock {
    size_t id;
    Instruction *first, *last;
    BasicBlock *next;
};
struct Mir {
    size_t count, block_count;
    // It `is_checked` where what it moves and lends was, before what it drops is added.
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
size_t input_count(const Instruction *i);
size_t operand_count(const Instruction *i);
Instruction *copy_instruction(Arena *arena, const Instruction *source);
Instruction *make_instruction(Arena *arena, BasicBlock *block, Instruction value);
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
void lower_runs(Checked *checked);
void lower_body(Checked *checked, Function *f, Arena *storage);
void lower(Checked *checked, Function *first);
bool lower_show(Checked *checked, Mir *mir, Instruction *call);
void operator_method_body(Checked *checked, Function *f);
bool lower_operator(Checked *checked, Mir *mir, Instruction *call);
void prepare_frame(Function *f, Arena *arena);
// Checks what the generic `f` moves and lends where an instance of it is to run before the walk of
// the program: one is made of a body that says nothing yet of what it drops.
void check_mir(Checked *checked, Function *f);
void finalize_mir(Checked *checked, Function *f, Arena *storage);
size_t first_method(const Checked *checked);
Layout table_layout(Type object);
void drop_method(Checked *checked, Function *drop);
void expand_destructors(Checked *checked, Function *f);
const char *trap_message(Trap trap);
// The relocations of a program, by their offsets.
typedef struct {
    Relocation *items;
    size_t count;
} Links;
Links sort_links(const Checked *checked);
// The place of the first link at `offset` or after it.
size_t first_link(Links links, size_t offset);
// A program whose bodies are dumped. Those of HIR show no link, so none is sorted for them.
typedef struct {
    const Checked *checked;
    Links links;
} Dumped;
// Appends the text of a body, or nothing for one the dump leaves out.
typedef void DumpBody(const Dumped *dumped, Buffer *out, const Function *f);
// Appends the bodies of a program, but for those of a `core` that is brought, in the order of their
// texts: a function before the closures in it, and the same whatever the order they were checked
// in.
void dump_bodies(const Dumped *dumped, Buffer *out, DumpBody *dump);
void dump_mir(const Checked *checked, Buffer *out);
void write_location(Buffer *out, const Function *f, const Expr *at);
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap);
