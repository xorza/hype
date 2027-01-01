#pragma once
#include "base/arena.h"
#include "base/intern.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/node.h"

// A header that is unified with others, or a type that is asked of one. What it writes is never
// rewritten: a type is known with the side it is of.
typedef struct Side Side;
typedef struct OpenParameter OpenParameter;
struct Side {
    // The parameters of an impl, each with its variable.
    Generics opened;
    // Those of the scope that what is asked of stands in, as they are met.
    OpenParameter *met;
};

struct Variable {
    Type assigned;
    Argument value;
    const Node *site;
    const char *name;
    Variable *next;
    // Of a header's parameter: that it is one, whether it stands for no type without a size, the
    // side of what it is assigned, and the last walk that came to it.
    bool of_header, sized;
    Side *side;
    size_t walk;
};

// What was found of the parameters of several headers as they are unified.
typedef struct Assigned Assigned;
typedef struct {
    Arena *arena;
    // The types that were unified, or are being, in the unification under way: one pair that does
    // not fit ends it all.
    Interner unified;
    // The last variable that was assigned, after those before it.
    Assigned *assigned;
    size_t walks;
} Headers;

typedef struct {
    enum { COMPATIBLE, ASSIGN_TYPES, MATCH_WRITTEN } action;
    Headers *headers;
    // Whose what is unified is, where it is of headers.
    Side *left, *right;
    // Where the types that were settled are made, or NULL where none is.
    Arena *arena;
} Unification;

Argument resolve_value(Argument arg);
bool open_argument(Argument arg);
bool open_arguments(Generics args);
Type resolve_type(Arena *arena, Type type);
bool overlapping_headers(Memory *memory, const Implementation *a, const Implementation *b);
Side *side_of(Arena *arena, const Implementation *impl);
// What `type` of `side` is, or what its parameter is assigned, followed to the end, with the side
// that is of.
Type followed(Headers *headers, Side **side, Type type);
// Whether `a` of `left` and `b` of `right` may be the same, by what is found so far. What that asks
// of the parameters is found with it.
bool unify_headers(Headers *headers, Side *left, Generics a, Side *right, Generics b);
// Forgets what was assigned since `mark` was the last.
void forget_since(Headers *headers, const Assigned *mark);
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
bool holds_variable(Type type, const Variable *needle, size_t depth);
bool unify(Type a, Type b, size_t depth, Unification mode);
Generics open_header(Arena *arena, Generics params);
bool valid_header(const Implementation *impl);
