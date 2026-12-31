#pragma once
#include "sema/program/ty.h"
#include "sema/value/builtin.h"
#include "syntax/node.h"

// Halfway from the largest finite binary16 to 2^16.
enum { HALF_LIMIT = 65520 };
#define F64_INFINITY UINT64_C(0x7ff0000000000000)

// The interval of magnitudes in the source format that round to infinity.
typedef struct {
    uint64_t first, infinity;
} FloatOverflow;
uint64_t float_op(Tag op, unsigned width, uint64_t left, uint64_t right);

bool convert_float(Type from, Type to, uint64_t value, uint64_t *bits);
uint64_t float_method(Builtin op, unsigned width, uint64_t a, uint64_t b, uint64_t c);
