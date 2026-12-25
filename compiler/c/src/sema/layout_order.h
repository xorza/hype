#pragma once
#include "check.h"

typedef struct LayoutNeed LayoutNeed;
void concrete_layouts(Checker *c, size_t records);
LayoutNeed *field_layouts(Checker *c);
Record *next_layout(const Record *owner, LayoutNeed **next);
