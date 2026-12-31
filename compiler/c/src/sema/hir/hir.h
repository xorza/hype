#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

typedef struct Binding Binding;
typedef struct Shape Shape;
typedef struct Choice Choice;
typedef struct Expr Expr;

typedef enum {
    EXACT,
    FITS,
    WRAPPING,
    WRAP_ADD,
    WRAP_SUB,
    WRAP_MUL,
    COUNT_ONES,
    LEADING_ZEROS,
    TRAILING_ZEROS,
    SQUARE_ROOT,
    FLOOR,
    CEIL,
    TRUNC,
    MUL_ADD,
    BUILTIN_COUNT
} Builtin;
const char *builtin_name(Builtin op);
size_t method_arity(Builtin op);
// What is known where a condition holds and where it does not. NULL: nothing.
typedef struct {
    const BuildCondition *taken, *missed;
} BuildFacts;
struct Binding {
    const char *name;
    Type type;
    const Token *at;
    bool mutable, guarded, invalid_name;
    enum { IMPLICIT_NAME, UNREAD_NAME, READ_NAME } usage;
    enum { NO_BORROW, BORROW_PARAM, BORROW_INNER } source;
    const Node *from;
    size_t slot, guard_slot;
    size_t occurrence;
    Constant *constant;
    Function *function;
    Trait *effect;
    const struct Expr *payload;
    Binding *outer, *previous;
};
struct Shape {
    const Expr *pattern;
    Shape *fields;
};

// A side of the `|` `of` that a case of an arm takes, inside of the side `around`, which another
// may stand beside. The next is of the same case.
struct Choice {
    const Expr *side, *of;
    const Choice *around, *next;
};
typedef enum {
    LITERAL,
    GLOBAL,
    PARAM_VALUE,
    BINDING,
    LET,
    TUPLE,
    ARRAY,
    INDEX,
    SEQUENCE_LENGTH,
    SLICE,
    UNSIZE,
    IMPLEMENTATION,
    ERASE,
    OWN,
    CLOSURE,
    UNMARK,
    TO_POINTER,
    STRUCT,
    VARIANT,
    PROJECT,
    BORROW,
    DEREF,
    UNPACK,
    WILD,
    BOUND,
    ALTERNATIVE,
    MATCH,
    CHOSEN,
    ARM,
    IS,
    BLOCK,
    BINARY,
    UNARY,
    BUILTIN,
    CALL,
    CALL_FN,
    FUNCTION_ADDRESS,
    TAKE,
    DROP,
    IF,
    WHILE,
    LOOP,
    BREAK,
    CONTINUE,
    RETURN,
    DEFER
} ExprKind;
typedef struct {
    Expr *guard;
    Shape **rows;
    const Choice **choices;
    uint32_t count;
    bool looped;
} MatchArm;
struct Expr {
    ExprKind kind;
    // Whether the compiler wrote the call to lend, as `&mut`, what a place leads to.
    bool lends_place;
    Type type;
    const Node *node;
    Expr *first, *next;
    const Member *label;
    const Constant *named;
    union {
        uint64_t bits;
        bool statements_only;
        Text text;
        const struct Number *number;
        const Parameter *parameter;
        Binding *binding;
        const Member *member;
        const Variant *variant;
        Tag op;
        struct {
            Builtin op;
            const Type *target;
        } operation;
        Function *callee;
        bool reserved;
        MatchArm *arm;
        size_t arity;
        size_t chosen;
    } value;
};
Type converted_type(const Expr *expr);
void show_text(Buffer *out, Text text);
void show_literal(Buffer *out, Type type, uint64_t bits);
uint64_t mask_of(Type type);
bool negative(Type type, uint64_t value);
uint64_t stored_bits(Type type, uint64_t value);
bool is_place(const Expr *value);
// Whether the name that `bound` binds, a pattern's `BOUND`, is a reference to what it matches.
bool binds_loan(const Expr *bound);
// Each expression stands at a node, whether a check or the lowering made it: a panic names its
// place.
Expr *new_expr(Arena *arena, const Node *node, ExprKind kind, Type type, Expr *first);
Tag assignment_op(Tag op);
const char *op_name(Tag op);
void dump_hir(const Checked *checked, Buffer *out);
