#pragma once
#include "sema/program/ty.h"
#include "source/text.h"

void show_text(Buffer *out, Text text);
void show_literal(Buffer *out, Type type, uint64_t bits);
