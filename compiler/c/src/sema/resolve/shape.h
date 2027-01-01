#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <stdbool.h>

// The shape of an item that the library declares for the compiler, a lang item or an intrinsic, is
// the item written in Hype, which the parser reads. Two names in it are looked at anew: a field
// `any` of a variant has the name that the library gives it, and `S`, `Cases` and `Bench` are a
// struct of its own with no parameters.
typedef struct {
    NodeKind kind;
    // Whether it is a `gpu fn`.
    bool on_gpu;
    Text name;
} ShapeHead;
// What `text` declares, by its first words alone.
ShapeHead shape_head(const char *text);
typedef struct {
    Syntax *syntax;
    const Node *item;
} ItemShape;
ItemShape read_shape(Arena *arena, const char *text);
// Writes what stands at `span` of `shape`.
void write_shape(Buffer *out, const ItemShape *shape, Span span);

typedef struct {
    ItemShape shape;
    // The type of the block that the item stands in, whose parameters are `T` and `N`, or one with
    // no name.
    Type owner;
    // The place of the item's own parameters among all that its types may name.
    size_t first;
    // Whether a `*T` stands for a pointer of the owner's kind.
    bool of_each_pointer;
} Within;
// Whether `type` is the one that `form` writes, or none where `form` is `NULL`.
bool type_fits(const Within *within, const Node *form, Type type);
// Whether `f` is declared as `form`, a function of `within`, but for the names of its parameters.
bool function_fits(const Within *within, const Node *form, const Function *f);
// Whether those of `declared` from `first` on are of the kinds that the list `form` has, and a
// value of the type that it has there.
bool parameters_fit(const Within *within, const Node *form, Generics declared, size_t first);
