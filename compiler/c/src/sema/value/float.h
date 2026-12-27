#pragma once
#include "sema/hir/hir.h"

// Halfway from the largest finite binary16 to 2^16.
enum { HALF_LIMIT = 65520 };
#define F64_INFINITY UINT64_C(0x7ff0000000000000)

// The interval of magnitudes in the source format that round to infinity.
typedef struct {
    uint64_t first, infinity;
} FloatOverflow;
FloatOverflow float_overflow(unsigned from, unsigned to);
uint64_t narrow_half(uint64_t wide_bits);
bool parse_float(unsigned width, Text digits, uint64_t *bits);
uint64_t integer_float(unsigned width, uint64_t value);
void show_float(Buffer *out, unsigned width, uint64_t bits);
uint64_t float_op(Tag op, unsigned width, uint64_t left, uint64_t right);

bool convert_float(Type from, Type to, uint64_t value, uint64_t *bits);
uint64_t float_method(Builtin op, unsigned width, uint64_t a, uint64_t b, uint64_t c);
