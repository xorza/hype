#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"

typedef struct {
    Record **items;
    size_t count;
} LayoutOrder;
void begin_record(Checker *c, Item *item);
Type declared_type(Checker *c, const Item *item);
// Reads the declarations that a value of the type holds.
void read_held(Checker *c, Type type);
void declare_fields(Checker *c, Record *record);
// Puts the values that the fields name into their types.
void settle_fields(Checker *c, Record *record);
LayoutOrder order_layouts(Checker *c);
// Whether a value of `type` holds one of `held`, or is one.
bool holds_by_value(Arena *arena, Type type, const Record *held);
