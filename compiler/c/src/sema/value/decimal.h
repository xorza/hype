#pragma once
#include "sema/value/float.h"
#include "source/text.h"

FloatOverflow float_overflow(unsigned from, unsigned to);
uint64_t narrow_half(uint64_t wide_bits);
bool parse_float(unsigned width, Text digits, uint64_t *bits);
uint64_t integer_float(unsigned width, uint64_t value);
void show_float(Buffer *out, unsigned width, uint64_t bits);
