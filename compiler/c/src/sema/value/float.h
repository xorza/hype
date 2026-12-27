#pragma once
#include "sema/hir/hir.h"

// Halfway from the largest finite f32 to 2^128, in f64 bits.
#define F32_OVERFLOW UINT64_C(0x47effffff0000000)
#define F64_INFINITY UINT64_C(0x7ff0000000000000)

bool parse_float(unsigned width, Text digits, uint64_t *bits);
uint64_t integer_float(unsigned width, uint64_t value);
void show_float(Buffer *out, unsigned width, uint64_t bits);
uint64_t float_op(Tag op, unsigned width, uint64_t left, uint64_t right);

bool convert_float(Type from, Type to, uint64_t value, uint64_t *bits);
uint64_t float_method(Builtin op, unsigned width, uint64_t a, uint64_t b, uint64_t c);
