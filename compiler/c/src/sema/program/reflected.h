#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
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

void advance(Expansion *item);
