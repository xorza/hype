#pragma once
#include "sema/hir/hir.h"
#include "sema/program/reflected.h"
#include "sema/resolve/checker.h"
#include "source/text.h"
#include "syntax/node.h"

typedef struct {
    Turn *first;
    size_t count;
    // Whether what the loop goes over is known: what is wrong with it is told.
    bool is_known;
} Turns;
typedef struct {
    Expansion first;
    // Whether what picks each branch and what each loop goes over is known.
    bool is_whole;
} UnrolledList;

bool type_property(Text name);
Reflected read_reflected(Checker *c, const Node *n);
// The turn of a `comptime for` whose word `name` is here, or null: one bound after it hides it.
const Turn *turn_of_name(const Checker *c, const char *name);
const Turn *turn_named(const Checker *c, const Node *node);
Turns turns(Checker *c, const Node *loop);
// The value that `of`, a text, a `bool`, a number or an `id`, stands for at `n`.
Expr *reflected_literal(Checker *c, const Node *n, Reflected of);
// Tells that `of`, which is no value, stands at `n` where one does.
void no_reflected_value(Checker *c, const Node *n, Reflected of);
// The `name` of a field or a variant that stands at `n`, in the `${ }` of a name. NULL where it is
// none, which is told.
const char *piece_name(Checker *c, const Node *n, const MadeFor *turns);
// The name that is put together at `n`, a `N_MADE_NAME`: of a field or a function, so no word of
// the language. NULL where it is none, which is told.
const char *made_name(Checker *c, const Node *n, const MadeFor *turns);
// The most turns that the `comptime for` loops of a body, or of a block of functions, take
// together.
enum { TURNS_MAX = 10000 };
void too_many_turns(Checker *c, const Node *iterable);

// Whether the place is in a turn of a `comptime for`. A name for a type is no turn.
bool in_turn(const Checker *c);
bool asks(Checker *c, const Node *n, const char *name);
size_t list_count(Reflected list);
