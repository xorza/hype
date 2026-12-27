#pragma once
#include "sema/drive/check.h"

typedef struct LayoutNeed LayoutNeed;
void concrete_layouts(Checker *c);
LayoutNeed *field_layouts(Checker *c);
Record *next_layout(const Record *owner, LayoutNeed **next);
