#include "float.h"
#include <math.h>
#include <stdio.h>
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
bool parse_float(unsigned width, const char *digits, uint64_t *bits) {
    char *end = NULL;
    if (width == 32) {
        *bits = pack32(strtof(digits, &end));
        return !*end && *bits < UINT32_C(0x7f800000);
    }
    *bits = pack64(strtod(digits, &end));
    return !*end && *bits < F64_INFINITY;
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
        FLOAT_OPERATIONS(x, y, pack32);
    }
    const double x = unpack64(left), y = unpack64(right);
    FLOAT_OPERATIONS(x, y, pack64);
}

// At a power of two, the interval that rounds to the value is wider above it.
// The nearest decimal may miss below even when the next one reads back.
static bool reads_back(char *s, unsigned width, uint64_t bits) {
    uint64_t read = 0;
    if (parse_float(width, s, &read) && read == bits) {
        return true;
    }
    const unsigned fraction = width == 32 ? 23 : 52;
    if (bits & ((UINT64_C(1) << fraction) - 1)) {
        return false;
    }
    char *digit = strchr(s, 'e');
    while (digit > s) {
        --digit;
        if (*digit == '.') {
            continue;
        }
        if (*digit != '9') {
            ++*digit;
            return parse_float(width, s, &read) && read == bits;
        }
        *digit = '0';
    }
    return false;
}

void show_float(Buffer *out, unsigned width, uint64_t bits) {
    const uint64_t sign = UINT64_C(1) << (width - 1);
    if (bits & sign) {
        repeat(out, '-', 1);
        bits ^= sign;
    }
    const double value = width == 32 ? (double)unpack32(bits) : unpack64(bits);
    char s[32];
    for (int places = 0; places <= 16; ++places) {
        const int n = snprintf(s, sizeof s, "%.*e", places, value);
        if (n < 0 || (size_t)n >= sizeof s) {
            abort();
        }
        if (reads_back(s, width, bits)) {
            break;
        }
        if (places == 16) {
            abort();
        }
    }
    char *e = strchr(s, 'e');
    const long exponent = strtol(e + 1, NULL, 10);
    const size_t magnitude = (size_t)(exponent < 0 ? -exponent : exponent);
    if (exponent < -5 || exponent >= 16) {
        append(out, (Text){s, (size_t)(e + 1 - s)});
        if (exponent < 0) {
            repeat(out, '-', 1);
        }
        decimal(out, magnitude);
        return;
    }
    if (s[1] == '.') {
        memmove(s + 1, s + 2, (size_t)(e - s - 2));
        e--;
    }
    const size_t count = (size_t)(e - s);
    if (exponent < 0) {
        write_string(out, "0.");
        repeat(out, '0', magnitude - 1);
        append(out, (Text){s, count});
        return;
    }
    const size_t whole = magnitude + 1;
    if (count <= whole) {
        append(out, (Text){s, count});
        repeat(out, '0', whole - count);
        write_string(out, ".0");
    } else {
        append(out, (Text){s, whole});
        repeat(out, '.', 1);
        append(out, (Text){s + whole, count - whole});
    }
}

uint64_t float_method(Builtin op, unsigned width, uint64_t a, uint64_t b, uint64_t c) {
    if (width == 32) {
        const float x = unpack32(a);
        switch (op) {
        case SQUARE_ROOT:
            return pack32(sqrtf(x));
        case FLOOR:
            return pack32(floorf(x));
        case CEIL:
            return pack32(ceilf(x));
        case TRUNC:
            return pack32(truncf(x));
        case MUL_ADD:
            return pack32(fmaf(x, unpack32(b), unpack32(c)));
        default:
            abort();
        }
    }
    const double x = unpack64(a);
    switch (op) {
    case SQUARE_ROOT:
        return pack64(sqrt(x));
    case FLOOR:
        return pack64(floor(x));
    case CEIL:
        return pack64(ceil(x));
    case TRUNC:
        return pack64(trunc(x));
    case MUL_ADD:
        break;
    default:
        abort();
    }
    return pack64(fma(x, unpack64(b), unpack64(c)));
}

bool convert_float(Type from, Type to, uint64_t value, uint64_t *bits) {
    if (from.kind != FLOAT) {
        const bool minus = negative(from, value);
        const uint64_t magnitude = minus ? (0 - value) & mask_of(from) : value;
        if (to.bits == 32) {
            const float x = (float)magnitude;
            *bits = pack32(minus ? -x : x);
        } else {
            const double x = (double)magnitude;
            *bits = pack64(minus ? -x : x);
        }
        return true;
    }
    const double x = from.bits == 32 ? (double)unpack32(value) : unpack64(value);
    if (to.kind == FLOAT) {
        if (from.bits == to.bits) {
            *bits = value;
        } else if (to.bits == 64) {
            *bits = pack64(x);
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
                *bits = pack32((float)x);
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
