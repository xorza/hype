#pragma once
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

typedef enum {
    // Neither a name nor one after a module's.
    PATH_NOTHING,
    // Its first name is one that the body or its generics declare.
    PATH_BODY,
    PATH_MODULE,
    PATH_ITEM,
    // An item that its module keeps to itself.
    PATH_UNSEEN,
    // A name of the language, whose item no package declares.
    PATH_LANG,
    PATH_UNDECLARED,
    // A name of a `use` that is told of as wrong.
    PATH_WRONG
} PathKind;
// What a name, or one after a module's, stands for. Reading one tells nothing.
typedef struct {
    PathKind kind;
    // Of `PATH_MODULE`, `PATH_ITEM` and `PATH_UNSEEN`.
    const Item *item;
    // The one that the last name is looked for in, where another stands before it.
    const Module *module;
    // The name that `kind` is said of.
    const Token *at;
} ItemPath;
ItemPath read_path(const Checker *c, const Node *n);
// Where no body is around `n`, or none of its names count, as in a type.
ItemPath read_module_path(const Module *m, const Node *n);
// The item or the module that `path`, read of `n`, names, which `here` uses. `NULL` where it may
// not or there is none, which is told.
const Item *item_at_path(Module *here, const Node *n, ItemPath path);
