#pragma once
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

typedef struct {
    Type type;
    const Variant *variant;
    const Node *base;
    enum { DECLARED_FIELDS, REFLECTED_FIELDS } fields;
} Constructor;
typedef enum { VALUE_CONSTRUCTOR, PATTERN_CONSTRUCTOR, MARKER_CONSTRUCTOR } Construction;
typedef struct {
    // Null where there is none, or none of the name, which is told.
    const Member *field;
    // Whether the module may name it. What it may not is told, and nothing is held to its type.
    bool is_seen;
    // Whether a name stands there, of a field or not.
    bool named;
} NamedField;

bool names_variant(Checker *c, const Node *id);
Constructor constructor(Checker *c, const Node *n, Type want, Construction use);
NamedField named_field(Checker *c, Constructor ctor, const Node *arg);
void rest_outside_pattern(Checker *c, const Node *n);
