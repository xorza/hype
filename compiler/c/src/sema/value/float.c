#include "float.h"
#include "builtin.h"
#include "decimal.h"
#include "integer.h"
#include "sema/program/ty.h"
#include "syntax/node.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

static uint32_t pack32(float value) {
    uint32_t bits = 0;
    memcpy(&bits, &value, sizeof bits);
    return bits;
}
static float unpack32(uint64_t bits) {
    const uint32_t low = (uint32_t)bits;
    float value = 0;
    memcpy(&value, &low, sizeof value);
    return value;
}
static uint64_t pack64(double value) {
    uint64_t bits = 0;
    memcpy(&bits, &value, sizeof bits);
    return bits;
}
static double unpack64(uint64_t bits) {
    double value = 0;
    memcpy(&value, &bits, sizeof value);
    return value;
}
static double unpack16(uint64_t bits) {
    const uint64_t sign = (bits & 0x8000U) << 48U;
    const uint64_t fraction = bits & 0x3ffU;
    const uint64_t exponent = (bits >> 10U) & 31U;
    if (!exponent) {
        return unpack64(sign | pack64((double)fraction * 0x1p-24));
    }
    const uint64_t wide = exponent == 31 ? 2047 : exponent + (1023 - 15);
    return unpack64(sign | (wide << 52U) | (fraction << 42U));
}
static uint64_t pack16(double value) {
    return narrow_half(pack64(value));
}
// The bits of a NaN that is computed here, where processors give different ones.
static uint64_t one_nan32(float value) {
    return value != value ? UINT32_C(0x7fc00000) : pack32(value);
}
static uint64_t one_nan64(double value) {
    return value != value ? UINT64_C(0x7ff8000000000000) : pack64(value);
}
#define FLOAT_OPERATIONS(a, b, pack)                                                               \
    switch (op) {                                                                                  \
    case V_ADD:                                                                                    \
        return pack((a) + (b));                                                                    \
    case V_SUB:                                                                                    \
        return pack((a) - (b));                                                                    \
    case V_MUL:                                                                                    \
        return pack((a) * (b));                                                                    \
    case V_DIV:                                                                                    \
        return pack((a) / (b));                                                                    \
    case V_EQ:                                                                                     \
        return (a) == (b);                                                                         \
    case V_NE:                                                                                     \
        return (a) != (b);                                                                         \
    case V_LT:                                                                                     \
        return (a) < (b);                                                                          \
    case V_LE:                                                                                     \
        return (a) <= (b);                                                                         \
    case V_GT:                                                                                     \
        return (a) > (b);                                                                          \
    case V_GE:                                                                                     \
        break;                                                                                     \
    default:                                                                                       \
        abort();                                                                                   \
    }                                                                                              \
    return (a) >= (b)

uint64_t float_op(Tag op, unsigned width, uint64_t left, uint64_t right) {
    if (op == V_NEG) {
        return left ^ (UINT64_C(1) << (width - 1));
    }
    if (width == 16) {
        const double x = unpack16(left), y = unpack16(right);
        FLOAT_OPERATIONS(x, y, pack16);
    }
    if (width == 32) {
        const float x = unpack32(left), y = unpack32(right);
        FLOAT_OPERATIONS(x, y, one_nan32);
    }
    const double x = unpack64(left), y = unpack64(right);
    FLOAT_OPERATIONS(x, y, one_nan64);
}

// Neither `trunc` nor `truncf` is called: the ones of TinyCC's `math.h` on Windows leave a result
// on the stack of the x87, which is full after eight calls, and go through an integer, which holds
// no infinity.
uint64_t float_method(Builtin op, unsigned width, uint64_t a, uint64_t b, uint64_t c) {
    if (width == 32) {
        const float x = unpack32(a);
        switch (op) {
        case SQUARE_ROOT:
            return one_nan32(sqrtf(x));
        case FLOOR:
            return one_nan32(floorf(x));
        case CEIL:
            return one_nan32(ceilf(x));
        case TRUNC:
            return one_nan32(x < 0 ? ceilf(x) : floorf(x));
        case MUL_ADD:
            return one_nan32(fmaf(x, unpack32(b), unpack32(c)));
        default:
            abort();
        }
    }
    const double x = width == 16 ? unpack16(a) : unpack64(a);
    double result = 0;
    switch (op) {
    case SQUARE_ROOT:
        result = sqrt(x);
        break;
    case FLOOR:
        result = floor(x);
        break;
    case CEIL:
        result = ceil(x);
        break;
    case TRUNC:
        result = x < 0 ? ceil(x) : floor(x);
        break;
    case MUL_ADD:
        result = width == 16 ? fma(x, unpack16(b), unpack16(c)) : fma(x, unpack64(b), unpack64(c));
        break;
    default:
        abort();
    }
    return width == 16 ? pack16(result) : one_nan64(result);
}

bool convert_float(Type from, Type to, uint64_t value, uint64_t *bits) {
    if (from.kind != FLOAT) {
        const bool minus = negative(from, value);
        const uint64_t magnitude = minus ? (0 - value) & mask_of(from) : value;
        if (to.bits == 16 && magnitude >= HALF_LIMIT) {
            return false;
        }
        *bits = integer_float(to.bits, magnitude);
        if (minus) {
            *bits |= UINT64_C(1) << (to.bits - 1U);
        }
        return true;
    }
    const double x = from.bits == 16   ? unpack16(value)
                     : from.bits == 32 ? (double)unpack32(value)
                                       : unpack64(value);
    if (to.kind == FLOAT) {
        if (from.bits > to.bits) {
            const FloatOverflow overflow = float_overflow(from.bits, to.bits);
            const uint64_t magnitude = value & (mask_of(from) >> 1U);
            if (magnitude >= overflow.first && magnitude < overflow.infinity) {
                return false;
            }
        }
        if (from.bits == to.bits) {
            *bits = value;
        } else if (to.bits == 16) {
            *bits = pack16(x);
        } else if (to.bits == 64) {
            *bits = one_nan64(x);
        } else {
            const uint64_t magnitude = pack64(x) & (UINT64_MAX >> 1U);
            if (magnitude < F64_INFINITY && x > 0x1.fffffep127) {
                *bits = UINT32_C(0x7f7fffff);
            } else if (magnitude < F64_INFINITY && x < -0x1.fffffep127) {
                *bits = UINT32_C(0xff7fffff);
            } else {
                *bits = one_nan32((float)x);
            }
        }
        return true;
    }
    if (!(x > -0x1p64 && x < 0x1p64)) {
        return false;
    }
    const uint64_t magnitude = (uint64_t)(x < 0 ? -x : x);
    const uint64_t mask = mask_of(to);
    if (to.kind == UNSIGNED) {
        if ((x < 0 && magnitude) || magnitude > mask) {
            return false;
        }
    } else if (magnitude > (mask >> 1U) + (x < 0 ? 1U : 0U)) {
        return false;
    }
    *bits = x < 0 ? (0 - magnitude) & mask : magnitude;
    return true;
}
