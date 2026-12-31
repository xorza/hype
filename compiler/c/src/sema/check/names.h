#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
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
