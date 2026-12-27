#include "float.h"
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
    const double x = unpack64(a);
    switch (op) {
    case SQUARE_ROOT:
        return one_nan64(sqrt(x));
    case FLOOR:
        return one_nan64(floor(x));
    case CEIL:
        return one_nan64(ceil(x));
    case TRUNC:
        return one_nan64(x < 0 ? ceil(x) : floor(x));
    case MUL_ADD:
        break;
    default:
        abort();
    }
    return one_nan64(fma(x, unpack64(b), unpack64(c)));
}

bool convert_float(Type from, Type to, uint64_t value, uint64_t *bits) {
    if (from.kind != FLOAT) {
        const bool minus = negative(from, value);
        const uint64_t magnitude = minus ? (0 - value) & mask_of(from) : value;
        *bits = integer_float(to.bits, magnitude);
        if (minus) {
            *bits |= UINT64_C(1) << (to.bits - 1U);
        }
        return true;
    }
    const double x = from.bits == 32 ? (double)unpack32(value) : unpack64(value);
    if (to.kind == FLOAT) {
        if (from.bits == to.bits) {
            *bits = value;
        } else if (to.bits == 64) {
            *bits = one_nan64(x);
        } else {
            const uint64_t magnitude = value & (UINT64_MAX >> 1U);
            if (magnitude >= F32_OVERFLOW && magnitude < F64_INFINITY) {
                return false;
            }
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
