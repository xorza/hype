#pragma once
#include "base/arena.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/source.h"
#include "syntax/node.h"

const char *field_name(Checker *c, const Node *n);
void duplicate_field(Checker *c, Span at, const char *name);

Type tuple_type_name(Checker *c, const Node *n);
void rest_outside_pattern(Checker *c, const Node *n);
bool sort_fields(Checker *c, Member *items, size_t length);
Type tuple_of(Arena *arena, Member *items, size_t length);
