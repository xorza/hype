#pragma once
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/text.h"
#include "syntax/node.h"

typedef struct {
    enum {
        NOT_REFLECTED,
        INVALID_REFLECTION,
        REFLECT_TYPE,
        REFLECT_FIELD,
        REFLECT_VARIANT,
        REFLECT_FIELDS,
        REFLECT_VARIANTS,
        REFLECT_TEXT,
        REFLECT_BOOL,
        REFLECT_INDEX,
        REFLECT_ID,
        REFLECT_DEFAULT
    } kind;
    Type owner;
    union {
        const Member *field;
        // Of an enum alone: a struct and a tuple are the one that they have.
        const Variant *variant;
        const char *text;
        size_t number;
    } part;
} Reflected;

typedef struct Turn Turn;
struct Turn {
    const Node *loop;
    const Turn *outer;
    const char *name;
    // The last one bound before it: a later one of its name hides it.
    const Binding *bindings;
    Reflected value;
};
typedef struct {
    Turn *first;
    size_t count;
    // Whether what the loop goes over is known: what is wrong with it is told.
    bool is_known;
} Turns;
typedef struct Expansion Expansion;
struct Expansion {
    const Node *node;
    const Turn *turn;
    Binding *bindings;
    // `after_loop` where a `comptime for` of the list ends before it.
    bool selected, original, after_loop;
    size_t prefix;
    Expansion *next;
};
typedef struct {
    Expansion first;
    // Whether what picks each branch and what each loop goes over is known.
    bool is_whole;
} UnrolledList;
bool type_property(Text name);
bool reflects(Checker *c, const Node *node);
Reflected read_reflected(Checker *c, const Node *n);
Type reflected_type(Checker *c, const Node *node);
// The turn of a `comptime for` whose word `name` is here, or null: one bound after it hides it.
const Turn *turn_of_name(const Checker *c, const char *name);
const Turn *turn_named(const Checker *c, const Node *node);
const Turn *variant_call(Checker *c, const Node *call);
Turns turns(Checker *c, const Node *loop);
Expr *turns_block(Checker *c, const Node *n, const Node *loop);
// Whether what `n` asks, a call of a function that the compiler answers, stands in `< >`, or the
// error.
bool known_right(Checker *c, const Node *n, const Node *callee);
// The value that `of`, a text, a `bool`, a number or an `id`, stands for at `n`.
Expr *reflected_literal(Checker *c, const Node *n, Reflected of);
Expr *reflected_value(Checker *c, const Node *n);
Expr *field_by_name(Checker *c, const Node *n, const Node *callee, Expr *value);
Expr *reflected_call(Checker *c, const Node *n, const Node *callee);
const char *reflected_name(Checker *c, const Node *n);

// Whether the place is in a turn of a `comptime for`. A name for a type is no turn.
bool in_turn(const Checker *c);
