#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/value/builtin.h"
#include "source/text.h"
#include "syntax/node.h"

typedef struct Shape Shape;
typedef struct Choice Choice;
typedef struct Expr Expr;
// What is known where a condition holds and where it does not. NULL: nothing.
typedef struct {
    const BuildCondition *taken, *missed;
} BuildFacts;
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
bool is_place(const Expr *value);
// Whether the name that `bound` binds, a pattern's `BOUND`, is a reference to what it matches.
bool binds_loan(const Expr *bound);
// Each expression stands at a node, whether a check or the lowering made it: a panic names its
// place.
Expr *new_expr(Arena *arena, const Node *node, ExprKind kind, Type type, Expr *first);
Tag assignment_op(Tag op);
const char *op_name(Tag op);

void show_body(Buffer *out, const Function *f);
