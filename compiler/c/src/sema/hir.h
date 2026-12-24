#pragma once
#include "driver/program.h"

typedef enum {
    UNKNOWN,
    UNIT,
    NEVER,
    BOOLEAN,
    CHARACTER,
    SIGNED,
    UNSIGNED,
    FLOAT,
    UNBOUND_INT,
    UNBOUND_FLOAT
} TypeKind;
typedef struct {
    TypeKind kind;
    unsigned bits;
    const char *name;
} Type;
typedef enum {
    EXACT,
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
typedef struct Binding Binding;
struct Binding {
    const char *name;
    Type type;
    const Token *at;
    bool mutable;
    size_t slot;
    size_t occurrence;
    Binding *outer, *previous;
};
typedef struct Function Function;
typedef struct Expr Expr;
typedef enum {
    LITERAL,
    BINDING,
    LET,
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
    union {
        uint64_t bits;
        Binding *binding;
        Tag op;
        Builtin builtin;
        Function *callee;
    } value;
};
typedef struct Mir Mir;
struct Function {
    const char *name, *qualified;
    Package *package;
    Module *module;
    const Node *node;
    Type result;
    size_t arity, index;
    Binding *params;
    Expr *body;
    Mir *mir;
    Function *next;
};
typedef struct {
    Program *program;
    Function *functions, *entry;
    size_t count;
} Checked;
void show_literal(Buffer *out, Type type, uint64_t bits);
uint64_t mask_of(Type type);
bool negative(Type type, uint64_t value);
Tag assignment_op(Tag op);
bool check(Checked *checked);
const char *op_name(Tag op);
void dump_hir(const Checked *checked, Buffer *out);
