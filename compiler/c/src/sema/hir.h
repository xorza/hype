#pragma once
#include "driver/program.h"

typedef enum { UNKNOWN, UNIT, NEVER, BOOLEAN, SIGNED, UNSIGNED } TypeKind;
typedef struct {
    TypeKind kind;
    unsigned bits;
    const char *name;
} Type;
typedef struct Binding Binding;
struct Binding {
    const char *name;
    Type type;
    const Token *at;
    bool mutable;
    size_t slot;
    Binding *outer;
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
    CALL,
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
        uint64_t integer;
        Binding *binding;
        Tag op;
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
uint64_t mask_of(Type type);
bool negative(Type type, uint64_t value);
Tag assignment_op(Tag op);
bool check(Checked *checked);
const char *op_name(Tag op);
void dump_hir(const Checked *checked, Buffer *out);
