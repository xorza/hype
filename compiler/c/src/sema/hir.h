#pragma once
#include "driver/program.h"
#include "intrinsic.h"
#include "lang.h"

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
typedef struct Machine Machine;
typedef struct Constant Constant;
typedef struct Turn Turn;
typedef struct Binding Binding;
struct Binding {
    const char *name;
    Type type;
    const Token *at;
    bool mutable, guarded;
    enum { NO_BORROW, BORROW_PARAM, BORROW_INNER } source;
    const Node *from;
    size_t slot, guard_slot;
    size_t occurrence;
    Constant *constant;
    Function *function;
    const Member *payload;
    Binding *outer, *previous;
};
typedef struct Expr Expr;
typedef struct Shape Shape;
struct Shape {
    const Expr *pattern, *side;
    Shape *fields;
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
struct Expr {
    ExprKind kind;
    Type type;
    const Node *node;
    Expr *first, *next;
    const Member *label;
    const Constant *named;
    union {
        uint64_t bits;
        Text text;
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
        struct {
            Expr *guard;
            Shape **rows;
            bool looped;
            size_t count;
        } arm;
        size_t arity;
        size_t chosen;
    } value;
};
typedef struct Mir Mir;
struct Function {
    const char *name, *qualified;
    Package *package;
    Module *module;
    const Node *node;
    Type result, owner;
    Generics generics;
    Function *origin, *instances;
    size_t depth;
    const Node *called_at;
    Function *caller;
    size_t arity, index, impl_count;
    Binding *params;
    Expr *body;
    Trait *trait;
    const Implementation *implementation;
    Intrinsic intrinsic;
    bool invalid, checking, per_instance, reflecting;
    Constant *constant;
    Mir *mir;
    Function *next, *next_method, *next_body;
};
struct Constant {
    const Item *item;
    Function *function;
    Constant *previous;
    Binding *scope;
    Function *enclosing;
    const Turn *turn;
    enum { UNCLASSIFIED, CLASSIFYING, TYPE_NAME, CONSTANT_VALUE } kind;
    enum { PENDING, EVALUATING, EVALUATED } state;
    Type type;
    Expr *value;
    size_t offset;
};

typedef struct Relocation Relocation;
struct Relocation {
    size_t offset, target;
    const Expr *referent;
    Relocation *next;
};

typedef struct {
    Program *program;
    LangItems lang;
    Function *functions, *entry, **tail, *builtin_methods, *text_eq;
    Function *bodies, **body_tail;
    size_t built, constant_depth;
    Machine *machine;
    Buffer constants;
    Relocation *relocations;
    size_t count;
} Checked;
Type converted_type(const Expr *expr);
void show_text(Buffer *out, Text text);
void show_literal(Buffer *out, Type type, uint64_t bits);
uint64_t mask_of(Type type);
bool negative(Type type, uint64_t value);
uint64_t stored_bits(Type type, uint64_t value);
bool is_place(const Expr *value);
Tag assignment_op(Tag op);
void check_packages(Program *program);
void check(Checked *checked);
const char *op_name(Tag op);
void dump_hir(const Checked *checked, Buffer *out);
