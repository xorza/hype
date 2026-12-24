#pragma once
#include "hir.h"

bool parse_float(unsigned width, const char *digits, uint64_t *bits);
void show_float(Buffer *out, unsigned width, uint64_t bits);
uint64_t float_op(Tag op, unsigned width, uint64_t left, uint64_t right);

bool convert_float(Type from, Type to, uint64_t value, uint64_t *bits);
uint64_t float_method(Builtin op, unsigned width, uint64_t a, uint64_t b, uint64_t c);
