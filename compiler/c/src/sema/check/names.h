#pragma once
#include "sema/drive/check.h"

typedef struct NameLink NameLink;
typedef struct {
    Binding *first, *base;
    NameLink **buckets;
} NameList;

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
// The turn of a `comptime for` whose word `name` is here, or null: one bound after it hides it.
const Turn *turn_of_name(const Checker *c, const char *name);
void check_binding_name(Syntax *syntax, Binding *binding);
void remember_binding(Checker *c, Binding *binding);
