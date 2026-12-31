#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

typedef struct NameLink NameLink;
typedef struct {
    Binding *first, *base;
    NameLink **buckets;
} NameList;

typedef struct BlockNames BlockNames;
struct BlockNames {
    const BlockNames *outer;
    NameList visible, history;
    size_t capacity;
    Arena scratch;
};

void start_names(Checker *c, BlockNames *block, const Node *statements);
void index_names(const Checker *c, BlockNames *block);
void end_names(Checker *c, BlockNames *block);
const Binding *shadowed_binding(const Checker *c, const Token *at);
void check_binding_name(Syntax *syntax, Binding *binding);
void remember_binding(Checker *c, Binding *binding);

Binding *local_binding(const Checker *c, const char *name);

// Tells that nothing can read `b`, which a condition binds.
void unread_name(Checker *c, const Binding *b);
// Has the name at `at` stand for `constant` from here on. The body holds no binding for it.
Binding *bind_constant(Checker *c, const Token *at, Constant *constant);
Binding *new_binding(Checker *c, const Token *at, Type type);
