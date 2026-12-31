#pragma once
#include "base/arena.h"
#include "base/intern.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/node.h"

struct Variable {
    Type assigned;
    Argument value;
    const Node *site;
    const char *name;
    Variable *next;
    // Of a header's parameter: whether it stands for no type without a size, and the last one that
    // was looked for in what it is assigned.
    bool sized;
    const Variable *seen_for;
};

typedef struct {
    Generics left, right;
    // The types that were unified, or are being: one pair that does not fit ends it all.
    Interner *unified;
    Arena *arena;
} Headers;

typedef struct {
    enum { COMPATIBLE, ASSIGN_TYPES, MATCH_WRITTEN } action;
    const Headers *headers;
    // Where the types that were settled are made, or NULL where none is.
    Arena *arena;
} Unification;

Argument resolve_value(Argument arg);
bool open_argument(Argument arg);
bool open_arguments(Generics args);
Type resolve_type(Arena *arena, Type type);
bool overlapping_headers(Memory *memory, const Implementation *a, const Implementation *b);
bool written_alike(Type a, Type b);
bool equate(Arena *arena, Type left, Type right);
bool holds_error(Type type, size_t depth);
bool error_among(Generics args, size_t depth);
bool mentions_parameter(Type type, const Parameter *p);
bool unresolved_projection(Type type);
Argument open_parameter(Arena *arena, const Parameter *p, Variable *v);
Type root_of(Type type);
Generics variable_arguments(Type type);
bool too_deep(size_t depth);
bool holds_variable(Type type, const Variable *needle, size_t depth, const Headers *headers);
bool unify(Type a, Type b, size_t depth, Unification mode);
Generics open_header(Arena *arena, Generics params);
bool valid_header(const Implementation *impl);
