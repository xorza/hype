#include "arm_ops.h"
#include "arm.h"
#include "sema/mir/mir.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "sema/value/decimal.h"
#include "sema/value/float.h"
#include "syntax/node.h"
#include <stdlib.h>

static void result(Arm *a, Condition condition) {
    inst(a, 0x9a9f07e0U | (((unsigned)condition ^ 1U) << 12U));
}
static void text_equal(Arm *a, const Instruction *i) {
    arm_operand_address(a, i->args[0]);
    inst(a, 0xf9400120);
    inst(a, 0xf9400521);
    arm_operand_address(a, i->args[1]);
    inst(a, 0xf9400122);
    inst(a, 0xf9400523);
    inst(a, 0xeb03003f);
    inst(a, 0x54000121);
    inst(a, 0xf100003f);
    inst(a, 0x540000e0);
    inst(a, 0x38401404);
    inst(a, 0x38401445);
    inst(a, 0x6b05009f);
    inst(a, 0x54000061);
    inst(a, 0xf1000421);
    inst(a, 0x54ffff61);
    result(a, i->data.op == V_EQ ? EQ : NE);
}
static void checked_width(Arm *a, const Instruction *i, Type type) {
    if (type.bits < 64) {
        inst(a, 0xaa0003e2);
        arm_narrow(a, 0, type);
        inst(a, 0xeb02001f);
        arm_trap(a, i, NE, OVERFLOW);
    }
}
static uint32_t float_width(unsigned bits) {
    return (bits == 16 ? 3U : bits == 64 ? 1U : 0U) << 22U;
}
static void arm_float_in(Arm *a, unsigned bits, unsigned to, unsigned from) {
    const uint32_t move = bits == 64 ? 0x9e270000U : 0x1e270000U;
    inst(a, move | float_width(bits) | (from << 5U) | to);
}
static void float_args(Arm *a, unsigned bits, size_t count) {
    for (size_t reg = 0; reg < count; reg++) {
        arm_float_in(a, bits, (unsigned)reg, (unsigned)reg);
    }
}
static void arm_float_out(Arm *a, unsigned bits) {
    inst(a, (bits == 64 ? 0x9e260000U : 0x1e260000U) | float_width(bits));
}
static void floating(Arm *a, const Instruction *i) {
    const Tag op = i->data.op;
    const unsigned bits = i->args[0].type.bits;
    const uint32_t width = float_width(bits);
    float_args(a, bits, i->arg_count);
    if (op >= V_EQ && op <= V_GE) {
        // Unordered comparisons set C and V and clear N and Z.
        static const Condition conditions[] = {EQ, NE, MI, LS, GT, GE};
        inst(a, 0x1e212000U | width);
        result(a, conditions[op - V_EQ]);
        return;
    }
    switch (op) {
    case V_NEG:
        inst(a, 0x1e214000U | width);
        break;
    case V_ADD:
        inst(a, 0x1e212800U | width);
        break;
    case V_SUB:
        inst(a, 0x1e213800U | width);
        break;
    case V_MUL:
        inst(a, 0x1e210800U | width);
        break;
    case V_DIV:
        inst(a, 0x1e211800U | width);
        break;
    default:
        abort();
    }
    arm_float_out(a, bits);
}
static void divide(Arm *a, const Instruction *i, Type type) {
    inst(a, 0xf100003f);
    arm_trap(a, i, EQ, ZERO_DIVISION);
    if (type.kind == SIGNED && i->data.op == V_DIV) {
        immediate(a, 2, UINT64_MAX << (type.bits - 1U));
        inst(a, 0xb100043f);
        inst(a, 0xfa420000);
        arm_trap(a, i, EQ, OVERFLOW);
    }
    inst(a, type.kind == SIGNED ? 0x9ac10c02U : 0x9ac10802U);
    inst(a, i->data.op == V_DIV ? 0xaa0203e0U : 0x9b018040U);
}

void arm_calculate(Arm *a, const Instruction *i) {
    const Type type = i->args[0].type;
    if (reference(type) && element_of(type)->kind == STR_TYPE) {
        text_equal(a, i);
        return;
    }
    arm_load(a, 0, i->args[0]);
    if (i->arg_count == 2) {
        arm_load(a, 1, i->args[1]);
    }
    if (type.kind == FLOAT) {
        floating(a, i);
        return;
    }
    const bool sign = type.kind == SIGNED;
    if (i->data.op >= V_EQ && i->data.op <= V_GE) {
        static const Condition signed_ops[] = {EQ, NE, LT, LE, GT, GE};
        static const Condition unsigned_ops[] = {EQ, NE, LO, LS, HI, HS};
        inst(a, 0xeb01001f);
        result(a, (sign ? signed_ops : unsigned_ops)[i->data.op - V_EQ]);
        return;
    }
    switch (i->data.op) {
    case V_ADD:
        inst(a, 0xab010000);
        arm_trap(a, i, sign ? VS : HS, OVERFLOW);
        break;
    case V_SUB:
        inst(a, 0xeb010000);
        arm_trap(a, i, sign ? VS : LO, OVERFLOW);
        break;
    case V_NEG:
        inst(a, 0xeb0003e0);
        arm_trap(a, i, VS, OVERFLOW);
        break;
    case V_MUL:
        inst(a, sign ? 0x9b417c03U : 0x9bc17c03U);
        inst(a, 0x9b017c00);
        inst(a, sign ? 0xeb80fc7fU : 0xf100007fU);
        arm_trap(a, i, NE, OVERFLOW);
        break;
    case V_DIV:
    case V_REM:
        divide(a, i, type);
        return;
    case V_NOT:
        inst(a, 0xaa2003e0);
        arm_narrow(a, 0, type);
        return;
    case V_BIT_AND:
        inst(a, 0x8a010000);
        return;
    case V_BIT_OR:
        inst(a, 0xaa010000);
        return;
    case V_BIT_XOR:
        inst(a, 0xca010000);
        return;
    case V_SHL:
    case V_SHR:
        inst(a, 0xf100003fU | ((uint32_t)type.bits << 10U));
        arm_trap(a, i, HS, OVERFLOW);
        inst(a, i->data.op == V_SHL ? 0x9ac12000U : sign ? 0x9ac12800U : 0x9ac12400U);
        arm_narrow(a, 0, type);
        return;
    default:
        abort();
    }
    checked_width(a, i, type);
}

static void compare_double(Arm *a, uint64_t bits) {
    immediate(a, 1, bits);
    inst(a, 0x9e670021);
    inst(a, 0x1e612000);
}
static void convert(Arm *a, const Instruction *i) {
    const Type from = i->args[0].type, to = converted_to(i);
    if (i->data.builtin.op == WRAPPING) {
        arm_narrow(a, 0, to);
    } else if (to.kind == CHARACTER) {
        immediate(a, 1, 0x10ffff);
        inst(a, 0xeb01001f);
        arm_trap(a, i, HI, NOT_CHAR);
        immediate(a, 1, 0xd800);
        immediate(a, 2, 0xe000);
        inst(a, 0xeb01001f);
        inst(a, 0xfa422002);
        arm_trap(a, i, LO, NOT_CHAR);
    } else if (from.kind == FLOAT) {
        if (to.kind == FLOAT && from.bits == to.bits) {
            return;
        }
        float_args(a, from.bits, 1);
        if (to.kind == FLOAT) {
            if (from.bits > to.bits) {
                const FloatOverflow overflow = float_overflow(from.bits, to.bits);
                inst(a, from.bits == 64 ? 0x9240f801U : 0x12007801U);
                immediate(a, 2, overflow.first);
                inst(a, 0xeb02003f);
                immediate(a, 2, overflow.infinity);
                inst(a, 0xfa422022);
                arm_trap(a, i, LO, OVERFLOW);
            }
            inst(a, 0x1e224000U | float_width(from.bits) | (float_width(to.bits) >> 7U));
            arm_float_out(a, to.bits);
        } else {
            if (from.bits != 64) {
                inst(a, 0x1e22c000U | float_width(from.bits));
            }
            const bool sign = to.kind == SIGNED;
            compare_double(a, sign ? UINT64_C(0xc3e0000000000000) : UINT64_C(0xbff0000000000000));
            arm_trap(a, i, sign ? LT : LE, OVERFLOW);
            compare_double(a, sign ? UINT64_C(0x43e0000000000000) : UINT64_C(0x43f0000000000000));
            arm_trap(a, i, GE, OVERFLOW);
            inst(a, sign ? 0x9e780000U : 0x9e790000U);
            checked_width(a, i, to);
        }
    } else if (to.kind == FLOAT) {
        if (to.bits == 16) {
            immediate(a, 1, HALF_LIMIT - 1);
            if (from.kind == SIGNED) {
                inst(a, 0x8b010001);
                immediate(a, 2, UINT64_C(2) * (HALF_LIMIT - 1));
                inst(a, 0xeb02003f);
            } else {
                inst(a, 0xeb01001f);
            }
            arm_trap(a, i, HI, OVERFLOW);
        }
        const uint32_t width = float_width(to.bits);
        inst(a, (from.kind == SIGNED ? 0x9e220000U : 0x9e230000U) | width);
        arm_float_out(a, to.bits);
    } else {
        if ((from.kind == SIGNED) != (to.kind == SIGNED)) {
            inst(a, 0xf100001f);
            arm_trap(a, i, MI, OVERFLOW);
        }
        checked_width(a, i, to);
    }
}
// Leaves the bits that an integer of the type `type` has, with zeros above.
static void without_sign(Arm *a, Type type) {
    if (type.kind == SIGNED) {
        type.kind = UNSIGNED;
        arm_narrow(a, 0, type);
    }
}
void arm_intrinsic(Arm *a, const Instruction *i) {
    const Builtin op = i->data.builtin.op;
    const Type type = i->args[0].type;
    const size_t count = i->arg_count;
    for (size_t reg = 0; reg < count; ++reg) {
        arm_load(a, (unsigned)reg, i->args[reg]);
    }
    switch (op) {
    case FITS:
        immediate(a, 8, 1);
        a->code.is_asked = true;
        convert(a, i);
        a->code.is_asked = false;
        inst(a, 0xaa0803e0);
        return;
    case EXACT:
    case WRAPPING:
        convert(a, i);
        return;
    case WRAP_ADD:
    case WRAP_SUB:
    case WRAP_MUL:
        inst(a, op == WRAP_ADD ? 0x8b010000U : op == WRAP_SUB ? 0xcb010000U : 0x9b017c00U);
        arm_narrow(a, 0, type);
        return;
    case COUNT_ONES:
        without_sign(a, type);
        inst(a, 0x9e670000);
        inst(a, 0x0e205800);
        inst(a, 0x0e31b800);
        inst(a, 0x0e013c00);
        return;
    case LEADING_ZEROS:
        without_sign(a, type);
        inst(a, 0xdac01000);
        inst(a, 0xd1000000U | ((64U - type.bits) << 10U));
        return;
    case TRAILING_ZEROS:
        if (type.bits < 64) {
            immediate(a, 1, UINT64_C(1) << type.bits);
            inst(a, 0xaa010000);
        }
        inst(a, 0xdac00000);
        inst(a, 0xdac01000);
        return;
    default:
        break;
    }
    const uint32_t width = float_width(type.bits);
    float_args(a, type.bits, count);
    switch (op) {
    case SQUARE_ROOT:
        inst(a, 0x1e21c000U | width);
        break;
    case FLOOR:
        inst(a, 0x1e254000U | width);
        break;
    case CEIL:
        inst(a, 0x1e24c000U | width);
        break;
    case TRUNC:
        inst(a, 0x1e25c000U | width);
        break;
    case MUL_ADD:
        inst(a, 0x1f010800U | width);
        break;
    default:
        abort();
    }
    arm_float_out(a, type.bits);
}
