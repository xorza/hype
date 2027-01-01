#include "x86_ops.h"
#include "image.h"
#include "sema/mir/mir.h"
#include "sema/program/ty.h"
#include "sema/value/builtin.h"
#include "sema/value/decimal.h"
#include "sema/value/float.h"
#include "source/text.h"
#include "syntax/node.h"
#include "x86.h"
#include <stdlib.h>

static void divide(X86 *e, const Instruction *i) {
    Buffer *out = e->code.out;
    const bool rem = i->data.op == V_REM;
    BYTES(out, "\x48\x85\xc9");
    x86_trap(e, i, 0x84, ZERO_DIVISION);
    if (i->args[0].type.kind == SIGNED) {
        BYTES(out, "\x48\x83\xf9\xff\x0f\x85");
        const size_t normal = displacement(out);
        if (rem) {
            BYTES(out, "\x31\xd2");
        } else {
            BYTES(out, "\x48\xf7\xd8");
            x86_trap(e, i, 0x80, OVERFLOW);
        }
        BYTES(out, "\xe9");
        const size_t end = displacement(out);
        set_displacement(out, normal, out->length);
        BYTES(out, "\x48\x99\x48\xf7\xf9");
        set_displacement(out, end, out->length);
    } else {
        BYTES(out, "\x31\xd2\x48\xf7\xf1");
    }
    if (rem) {
        BYTES(out, "\x48\x89\xd0");
    }
}

static void widen_halves(Buffer *out, size_t count) {
    for (size_t reg = 0; reg < count; ++reg) {
        BYTES(out, "\xc4\xe2\x79\x13");
        little(out, 0xc0 + reg * 9, 1);
    }
}

static void to_half(Buffer *out, unsigned from) {
    if (from == 64) {
        // Round to odd at 24 bits so that rounding again to 11 preserves which side of
        // a midpoint the double was on. See docs/research/2026-12-25-f16.md.
        BYTES(out, "\x66\x48\x0f\x7e\xc0\xa9\xff\xff\xff\x1f\x0f\x95\xc1\xc1\xe1\x1d");
        BYTES(out, "\x48\x25\x00\x00\x00\xe0\x48\x09\xc8\x66\x48\x0f\x6e\xc0\xf2\x0f\x5a\xc0");
    }
    BYTES(out, "\xc4\xe3\x79\x1d\xc0\x00\x66\x0f\xc5\xc0\x00");
}

static void floating(Buffer *out, Tag op, unsigned width) {
    if (op == V_NEG) {
        BYTES(out, "\x48\x0f\xba\xf8");
        little(out, width - 1, 1);
        return;
    }
    const bool comparison = op >= V_EQ && op <= V_GE;
    if (op == V_GT || op == V_GE) {
        BYTES(out, "\x48\x91");
    }
    BYTES(out, "\x66\x48\x0f\x6e\xc0\x66\x48\x0f\x6e\xc9");
    if (width == 16) {
        widen_halves(out, 2);
    }
    little(out, width == 64 ? 0xf2U : 0xf3U, 1);
    BYTES(out, "\x0f");
    if (comparison) {
        static const unsigned predicates[] = {0, 4, 1, 2, 1, 2};
        BYTES(out, "\xc2\xc1");
        little(out, predicates[op - V_EQ], 1);
        BYTES(out, "\x66\x0f\x7e\xc0\x83\xe0\x01");
        return;
    }
    switch (op) {
    case V_ADD:
        BYTES(out, "\x58");
        break;
    case V_SUB:
        BYTES(out, "\x5c");
        break;
    case V_MUL:
        BYTES(out, "\x59");
        break;
    case V_DIV:
        BYTES(out, "\x5e");
        break;
    default:
        abort();
    }
    BYTES(out, "\xc1");
    if (width == 16) {
        to_half(out, 32);
    } else {
        BYTES(out, "\x66\x48\x0f\x7e\xc0");
    }
}
static void checked_width(X86 *e, const Instruction *i, Type to) {
    if (to.bits == 64) {
        return;
    }
    Buffer *out = e->code.out;
    BYTES(out, "\x48\x89\xc1");
    x86_normalize(out, to);
    BYTES(out, "\x48\x39\xc8");
    x86_trap(e, i, 0x85, OVERFLOW);
}

void x86_calculate(X86 *e, const Instruction *i) {
    Buffer *out = e->code.out;
    const Type type = i->args[0].type;
    const bool sign = type.kind == SIGNED;
    if (i->data.op != V_NEG && i->data.op != V_NOT) {
        x86_load(e, i->args[1]);
        BYTES(out, "\x48\x89\xc1");
    }
    x86_load(e, i->args[0]);
    if (type.kind == FLOAT) {
        floating(out, i->data.op, type.bits);
        return;
    }
    if (i->data.op >= V_EQ && i->data.op <= V_GE) {
        static const unsigned signed_codes[] = {0x94, 0x95, 0x9c, 0x9e, 0x9f, 0x9d};
        static const unsigned unsigned_codes[] = {0x94, 0x95, 0x92, 0x96, 0x97, 0x93};
        BYTES(out, "\x48\x39\xc8\x0f");
        little(out, (sign ? signed_codes : unsigned_codes)[i->data.op - V_EQ], 1);
        BYTES(out, "\xc0\x0f\xb6\xc0");
        return;
    }
    switch (i->data.op) {
    case V_NEG:
        BYTES(out, "\x48\xf7\xd8");
        break;
    case V_NOT:
        BYTES(out, "\x48\xf7\xd0");
        x86_normalize(out, type);
        return;
    case V_ADD:
        BYTES(out, "\x48\x01\xc8");
        break;
    case V_SUB:
        BYTES(out, "\x48\x29\xc8");
        break;
    case V_MUL:
        if (sign) {
            BYTES(out, "\x48\x0f\xaf\xc1");
        } else {
            BYTES(out, "\x48\xf7\xe1");
        }
        break;
    case V_DIV:
    case V_REM:
        divide(e, i);
        break;
    case V_BIT_AND:
        BYTES(out, "\x48\x21\xc8");
        return;
    case V_BIT_OR:
        BYTES(out, "\x48\x09\xc8");
        return;
    case V_BIT_XOR:
        BYTES(out, "\x48\x31\xc8");
        return;
    case V_SHL:
    case V_SHR:
        BYTES(out, "\x48\x83\xf9");
        little(out, type.bits, 1);
        x86_trap(e, i, 0x83, OVERFLOW);
        BYTES(out, "\x48\xd3");
        little(out, i->data.op == V_SHL ? 0xe0U : sign ? 0xf8U : 0xe8U, 1);
        x86_normalize(out, type);
        return;
    default:
        abort();
    }
    if (i->data.op != V_DIV && i->data.op != V_REM) {
        x86_trap(e, i, sign ? 0x80U : 0x82U, OVERFLOW);
    }
    checked_width(e, i, type);
}

static void int_to_float(Buffer *out, Type from, unsigned width) {
    const unsigned prefix = width == 32 ? 0xf3U : 0xf2U;
    size_t done = 0;
    if (from.kind == UNSIGNED && from.bits == 64) {
        // For the unsigned upper half, retain any lost bit in the low bit
        // of the half so that conversion rounds once, then double exactly.
        BYTES(out, "\x48\x85\xc0\x0f\x89");
        const size_t low = displacement(out);
        BYTES(out, "\x48\x89\xc1\x83\xe1\x01\x48\xd1\xe8\x48\x09\xc8");
        little(out, prefix, 1);
        BYTES(out, "\x48\x0f\x2a\xc0");
        little(out, prefix, 1);
        BYTES(out, "\x0f\x58\xc0\xe9");
        done = displacement(out);
        set_displacement(out, low, out->length);
    }
    little(out, prefix, 1);
    BYTES(out, "\x48\x0f\x2a\xc0");
    if (done) {
        set_displacement(out, done, out->length);
    }
    BYTES(out, "\x66\x48\x0f\x7e\xc0");
}
static void compare_double(Buffer *out, uint64_t limit) {
    BYTES(out, "\x48\xb8");
    little(out, limit, 8);
    BYTES(out, "\x66\x48\x0f\x6e\xc8\x66\x0f\x2e\xc1");
}
static void float_to_int(X86 *e, const Instruction *i, Type to) {
    Buffer *out = e->code.out;
    if (i->args[0].type.bits < 64) {
        BYTES(out, "\xf3\x0f\x5a\xc0");
    }
    // The lower comparison also rejects unordered inputs. A negative
    // fraction greater than -1 truncates to unsigned zero.
    if (to.kind == UNSIGNED) {
        compare_double(out, UINT64_C(0xbff0000000000000));
        x86_trap(e, i, 0x86, OVERFLOW);
    } else {
        compare_double(out, UINT64_C(0xc3e0000000000000));
        x86_trap(e, i, 0x82, OVERFLOW);
    }
    size_t done = 0;
    if (to.kind == UNSIGNED && to.bits == 64) {
        compare_double(out, UINT64_C(0x43f0000000000000));
        x86_trap(e, i, 0x83, OVERFLOW);
        compare_double(out, UINT64_C(0x43e0000000000000));
        BYTES(out, "\x0f\x82");
        const size_t low = displacement(out);
        BYTES(out, "\xf2\x0f\x5c\xc1\xf2\x48\x0f\x2c\xc0\x48\x0f\xba\xe8\x3f\xe9");
        done = displacement(out);
        set_displacement(out, low, out->length);
    } else {
        compare_double(out, UINT64_C(0x43e0000000000000));
        x86_trap(e, i, 0x83, OVERFLOW);
    }
    BYTES(out, "\xf2\x48\x0f\x2c\xc0");
    if (done) {
        set_displacement(out, done, out->length);
    }
    checked_width(e, i, to);
}
static void convert(X86 *e, const Instruction *i) {
    Buffer *out = e->code.out;
    const Type from = i->args[0].type, to = converted_to(i);
    if (i->data.builtin.op == WRAPPING) {
        x86_normalize(out, to);
    } else if (to.kind == CHARACTER) {
        BYTES(out, "\x48\x3d\xff\xff\x10\x00");
        x86_trap(e, i, 0x87, NOT_CHAR);
        BYTES(out, "\x48\x8d\x88\x00\x28\xff\xff\x48\x81\xf9\x00\x08\x00\x00");
        x86_trap(e, i, 0x82, NOT_CHAR);
    } else if (from.kind == FLOAT) {
        if (to.kind == FLOAT && to.bits == from.bits) {
            return;
        }
        BYTES(out, "\x66\x48\x0f\x6e\xc0");
        if (from.bits == 16) {
            widen_halves(out, 1);
        }
        if (to.kind != FLOAT) {
            float_to_int(e, i, to);
            return;
        }
        if (from.bits > to.bits) {
            // The interval ends before infinity, so infinities and NaNs pass through.
            const FloatOverflow overflow = float_overflow(from.bits, to.bits);
            BYTES(out, "\x48\x0f\xba\xf0");
            little(out, from.bits - 1U, 1);
            BYTES(out, "\x48\xb9");
            little(out, overflow.first, 8);
            BYTES(out, "\x48\x29\xc8\x48\xb9");
            little(out, overflow.infinity - overflow.first, 8);
            BYTES(out, "\x48\x39\xc8");
            x86_trap(e, i, 0x82, OVERFLOW);
        }
        if (to.bits == 16) {
            to_half(out, from.bits);
        } else if (to.bits == 64) {
            BYTES(out, "\xf3\x0f\x5a\xc0\x66\x48\x0f\x7e\xc0");
        } else {
            if (from.bits == 64) {
                BYTES(out, "\xf2\x0f\x5a\xc0");
            }
            BYTES(out, "\x66\x0f\x7e\xc0");
        }
    } else if (to.kind == FLOAT && to.bits == 16) {
        if (from.kind == SIGNED) {
            BYTES(out, "\x48\x8d\x88");
            imm32(out, HALF_LIMIT - 1);
            BYTES(out, "\x48\x81\xf9");
            imm32(out, UINT64_C(2) * (HALF_LIMIT - 1));
        } else {
            BYTES(out, "\x48\x3d");
            imm32(out, HALF_LIMIT - 1);
        }
        x86_trap(e, i, 0x87, OVERFLOW);
        BYTES(out, "\xf3\x48\x0f\x2a\xc0");
        to_half(out, 32);
    } else if (to.kind == FLOAT) {
        int_to_float(out, from, to.bits);
    } else {
        if ((from.kind == SIGNED) != (to.kind == SIGNED)) {
            BYTES(out, "\x48\x85\xc0");
            x86_trap(e, i, 0x88, OVERFLOW);
        }
        checked_width(e, i, to);
    }
}
// Leaves the bits that an integer of the type `type` has, with zeros above.
static void without_sign(Buffer *out, Type type) {
    if (type.kind == SIGNED) {
        type.kind = UNSIGNED;
        x86_normalize(out, type);
    }
}
void x86_intrinsic(X86 *e, const Instruction *i) {
    Buffer *out = e->code.out;
    const Builtin op = i->data.builtin.op;
    const Type type = i->args[0].type;
    if (op == MUL_ADD) {
        x86_load(e, i->args[2]);
        BYTES(out, "\x66\x48\x0f\x6e\xd0");
        x86_load(e, i->args[1]);
        BYTES(out, "\x66\x48\x0f\x6e\xc8");
    } else if (method_arity(op)) {
        x86_load(e, i->args[1]);
        BYTES(out, "\x48\x89\xc1");
    }
    x86_load(e, i->args[0]);
    switch (op) {
    case FITS:
        BYTES(out, "\x41\xb8\x01\0\0\0");
        e->code.is_asked = true;
        convert(e, i);
        e->code.is_asked = false;
        BYTES(out, "\x44\x89\xc0");
        return;
    case EXACT:
    case WRAPPING:
        convert(e, i);
        return;
    case WRAP_ADD:
    case WRAP_SUB:
    case WRAP_MUL:
        if (op == WRAP_ADD) {
            BYTES(out, "\x48\x01\xc8");
        } else if (op == WRAP_SUB) {
            BYTES(out, "\x48\x29\xc8");
        } else {
            BYTES(out, "\x48\x0f\xaf\xc1");
        }
        x86_normalize(out, type);
        return;
    case COUNT_ONES:
        without_sign(out, type);
        BYTES(out, "\xf3\x48\x0f\xb8\xc0");
        return;
    case LEADING_ZEROS:
        without_sign(out, type);
        BYTES(out, "\xf3\x48\x0f\xbd\xc0\x83\xe8");
        little(out, 64 - type.bits, 1);
        return;
    case TRAILING_ZEROS:
        if (type.bits < 64) {
            BYTES(out, "\x48\x0f\xba\xe8");
            little(out, type.bits, 1);
        }
        BYTES(out, "\xf3\x48\x0f\xbc\xc0");
        return;
    default:
        break;
    }
    BYTES(out, "\x66\x48\x0f\x6e\xc0");
    const unsigned width = type.bits == 16 ? (op == MUL_ADD ? 64U : 32U) : type.bits;
    if (type.bits == 16) {
        widen_halves(out, i->arg_count);
        if (op == MUL_ADD) {
            BYTES(out, "\xf3\x0f\x5a\xc0\xf3\x0f\x5a\xc9\xf3\x0f\x5a\xd2");
        }
    }
    if (op == SQUARE_ROOT) {
        little(out, width == 32 ? 0xf3U : 0xf2U, 1);
        BYTES(out, "\x0f\x51\xc0");
    } else if (op == MUL_ADD) {
        BYTES(out, "\xc4\xe2");
        little(out, width == 32 ? 0x71U : 0xf1U, 1);
        BYTES(out, "\xa9\xc2");
    } else {
        BYTES(out, "\x66\x0f\x3a");
        little(out, width == 32 ? 0x0aU : 0x0bU, 1);
        BYTES(out, "\xc0");
        little(out, (unsigned)(op - FLOOR) + 1U, 1);
    }
    if (type.bits == 16) {
        to_half(out, width);
    } else {
        BYTES(out, "\x66\x48\x0f\x7e\xc0");
    }
}
