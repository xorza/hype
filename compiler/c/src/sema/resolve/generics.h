#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

#define TYPES_OF_VALUE                                                                             \
    "a value takes no types in `< >`: a comparison before a comma stands in parentheses, as `(a "  \
    "< b)`"

const Parameter *parameter_named(Generics g, const char *name);
Generics parameters(Checker *c, Generics outer, const Node *owner);
bool check_impl_parameters(Checker *c, Generics used);
bool read_generic_value(Checker *c, const Node *n, Type type, Argument *out);
void wrong_generic_count(Checker *c, const Node *at, const char *name, size_t min, size_t max,
                         size_t written);
void refuse_unsized(Checker *c, const Node *at, Type type);
void refuse_generic(Checker *c, const Node *at, Type type);
void check_element(Checker *c, const Node *at, Type type);
bool accepts_argument(Checker *c, const Node *at, const char *name, const Parameter *p, Type type);
// Whether the arguments of a value of `type` are ones its item takes, each of them asked.
bool read_argument(Checker *c, const Node *n, const char *name, const Parameter *p, Argument *out);
bool accepts_arguments(Checker *c, const Node *at, Type type);
void check_argument_uses(Checker *c);
// Those whose types name a value, once each is in its place.
void settle_argument_uses(Checker *c);
bool read_arguments(Checker *c, const Node *at, const char *name, Generics args, size_t first,
                    size_t count);
// Whether a value parameter of `g` is of no type that one has, which is told of.
bool wrong_value_type(Generics g);
// The argument that the literal `e` is, a number or a text.
Argument literal_argument(Checker *c, const Expr *e);
// What tells that a value parameter of `type` takes no value such as the one written.
const char *expected_value(Arena *arena, Type type);
bool taken_in_header(Checker *c, const Node *at, Type type, KeptNames names);
// Whether the kept type that `c` read for a header names what is read later, and waits for who asks
// then. One that is wrong otherwise, by the errors since `errors_before`, waits for no value.
bool unread(const Checker *c, size_t errors_before);
Type default_type(Checker *c, const Item *item, Parameter *p);
Type infer_instance(Checker *c, const Node *base, Record *master);
Type read_instance(Checker *c, const Item *item, const Node *site);
bool complete_arguments(Checker *c, const Node *n, Generics args);
