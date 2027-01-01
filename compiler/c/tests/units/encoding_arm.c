#include "codegen/abi.h"
#include "codegen/arm.h"
#include "codegen/image.h"
#include "encoding.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "source/text.h"
#include "syntax/node.h"
#include "target/platform.h"

// What encodes one instruction is the files' own.
#include "codegen/arm.c"     // NOLINT(bugprone-suspicious-include)
#include "codegen/arm_ops.c" // NOLINT(bugprone-suspicious-include)
#include "codegen/imports.h"

static const Target on_linux = {.arch = ARCH_AARCH64, .os = OS_LINUX};
static uint32_t word_at(const Buffer *code, size_t at) {
    uint32_t word = 0;
    for (size_t i = 0; i < 4; i++) {
        word |= (uint32_t)(unsigned char)code->data[at + i] << (8 * i);
    }
    return word;
}
// Leaves out how `count` operands come to their registers, and what each check that fails does: the
// branch over it is one to itself.
static void only_operation(const Arm *a, size_t count) {
    Buffer *code = a->code.out;
    size_t end = 0;
    for (size_t at = count * 4; at < code->length;) {
        uint32_t word = word_at(code, at);
        const uint32_t distance = (word >> 5U & 0x7ffffU) * 4;
        const bool over_panic = word >> 24U == 0x54 && distance > 48 && distance < 1024;
        if (over_panic) {
            word &= 0xff00001fU;
        }
        patch(code, end, word, 4);
        end += 4;
        at += over_panic ? distance : 4;
    }
    code->length = end;
}
static void calculated(Arm *a, Tag op, const char *type) {
    Tested t = {0};
    tested_operator(&t, op, type);
    arm_calculate(a, &t.instruction);
    only_operation(a, op == V_NEG || op == V_NOT ? 1 : 2);
}
static void built_in(Arm *a, Builtin op, const char *type) {
    Tested t = {0};
    tested_builtin(&t, op, type, type);
    arm_intrinsic(a, &t.instruction);
    only_operation(a, 1 + method_arity(op));
}
static void converted(Arm *a, Builtin op, const char *from, const char *to) {
    Tested t = {0};
    tested_builtin(&t, op, from, to);
    arm_intrinsic(a, &t.instruction);
    only_operation(a, 1);
}
static void loaded(Arm *a, const char *type) {
    arm_load(a, 3, (Operand){.type = primitive(type), .slot = NEAR});
    only_operation(a, 1);
}

// A jump over a call back to it, and the addresses of `data` and of the call, each of the page the
// code is in.
static bool linked_at(Arm *a, size_t data) {
    a->fixes = NULL;
    a->code.sites.data = data;
    fix(a, (ArmFix){.offset = 8, .kind = JUMP_FIX});
    fix(a, (ArmFix){.offset = 0, .kind = CALL_FIX});
    fix(a, (ArmFix){.base = &a->code.sites.data, .kind = ADDRESS_FIX, .reg = 9});
    fix(a, (ArmFix){.offset = 8, .kind = ADDRESS_FIX, .reg = 30});
    return arm_finish(a);
}

static void immediates(Arm *a) {
    immediate(a, 3, 0);
    IS(a->code.out,
       "\x03\x00\x80\xd2"); // mov x3, #0
    immediate(a, 3, 0xffff);
    IS(a->code.out,
       "\xe3\xff\x9f\xd2"); // movz x3, #0xffff
    immediate(a, 30, UINT64_C(0x1234000056780000));
    IS(a->code.out,
       "\x1e\xcf\xaa\xd2"   // movz x30, #0x5678, lsl #16
       "\x9e\x46\xe2\xf2"); // movk x30, #0x1234, lsl #48
    immediate(a, 0, UINT64_MAX);
    IS(a->code.out,
       "\xe0\xff\x9f\xd2"   // movz x0, #0xffff
       "\xe0\xff\xbf\xf2"   // movk x0, #0xffff, lsl #16
       "\xe0\xff\xdf\xf2"   // movk x0, #0xffff, lsl #32
       "\xe0\xff\xff\xf2"); // movk x0, #0xffff, lsl #48
}
static void places(Arm *a) {
    const Type numbers = tested_numbers(a->code.out->arena), slice = {.kind = SLICE_TYPE};
    const Member member = {.offset = 24};
    const Projection field = {.kind = FIELD_PATH, .step.member = &member};
    const Projection target = {.kind = DEREF_PATH};
    const Projection item = {.kind = INDEX_PATH, .step.range.start = FAR, .container = numbers};
    const Projection range = {.kind = RANGE_PATH, .step.range = {.start = FAR, .end = NEAR}};
    const Instruction near = {.kind = COPY, .dest = NEAR};
    local_address(a, 9, NEAR);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"); // sub x9, x29, #4095
    local_address(a, 11, FAR);
    IS(a->code.out,
       "\x0c\x00\x82\xd2"   // mov x12, #4096
       "\xab\x03\x0c\xcb"); // sub x11, x29, x12
    address(a, NEAR, &field);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x0c\x03\x80\xd2"   // mov x12, #24
       "\x29\x01\x0c\x8b"); // add x9, x9, x12
    address(a, NEAR, &target);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x29\x01\x40\xf9"); // ldr x9, [x9]
    address(a, NEAR, &item);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x0c\x00\x82\xd2"   // mov x12, #4096
       "\xab\x03\x0c\xcb"   // sub x11, x29, x12
       "\x6b\x01\x40\xf9"   // ldr x11, [x11]
       "\x0c\x80\x80\xd2"   // mov x12, #1024
       "\x6b\x7d\x0c\x9b"   // mul x11, x11, x12
       "\x29\x01\x0b\x8b"); // add x9, x9, x11
    adjusted(a, NEAR, NULL, 65536);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x2c\x00\xa0\xd2"   // movz x12, #1, lsl #16
       "\x29\x01\x0c\x8b"); // add x9, x9, x12
    loaded(a, "u8");
    IS(a->code.out,
       "\x23\x01\x40\x39"   // ldrb w3, [x9]
       "\x63\x1c\x40\xd3"); // ubfx x3, x3, #0, #8
    loaded(a, "i16");
    IS(a->code.out,
       "\x23\x01\x40\x79"   // ldrh w3, [x9]
       "\x63\x3c\x40\x93"); // sbfx x3, x3, #0, #16
    loaded(a, "i17");
    IS(a->code.out,
       "\x23\x01\x40\xb9"   // ldr w3, [x9]
       "\x63\x40\x40\x93"); // sbfx x3, x3, #0, #17
    loaded(a, "u64");
    IS(a->code.out,
       "\x23\x01\x40\xf9"); // ldr x3, [x9]
    loaded(a, "f32");
    IS(a->code.out,
       "\x23\x01\x40\xb9"); // ldr w3, [x9]
    arm_load(a, 1, constant("i7", 0x7f));
    IS(a->code.out,
       "\xe1\xff\x9f\xd2"   // movz x1, #0xffff
       "\xe1\xff\xbf\xf2"   // movk x1, #0xffff, lsl #16
       "\xe1\xff\xdf\xf2"   // movk x1, #0xffff, lsl #32
       "\xe1\xff\xff\xf2"); // movk x1, #0xffff, lsl #48
    arm_load(a, 1, constant("u7", 0x7f));
    IS(a->code.out,
       "\xe1\x0f\x80\xd2"); // mov x1, #0x7f
    store(a, &near, 0, 1);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x00\x39"); // strb w0, [x9]
    store(a, &near, 0, 2);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x00\x79"); // strh w0, [x9]
    store(a, &near, 0, 4);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x00\xb9"); // str w0, [x9]
    store(a, &near, 8, 8);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x0c\x01\x80\xd2"   // mov x12, #8
       "\x29\x01\x0c\x8b"   // add x9, x9, x12
       "\x20\x01\x00\xf9"); // str x0, [x9]
    copy_bytes(a, 0);
    IS(a->code.out, "");
    copy_bytes(a, 1);
    IS(a->code.out,
       "\x4d\x01\x40\x39"   // ldrb w13, [x10]
       "\x2d\x01\x00\x39"); // strb w13, [x9]
    copy_bytes(a, 2);
    IS(a->code.out,
       "\x4d\x01\x40\x79"   // ldrh w13, [x10]
       "\x2d\x01\x00\x79"); // strh w13, [x9]
    copy_bytes(a, 4);
    IS(a->code.out,
       "\x4d\x01\x40\xb9"   // ldr w13, [x10]
       "\x2d\x01\x00\xb9"); // str w13, [x9]
    copy_bytes(a, 8);
    IS(a->code.out,
       "\x4d\x01\x40\xf9"   // ldr x13, [x10]
       "\x2d\x01\x00\xf9"); // str x13, [x9]
    copy_bytes(a, 31);
    IS(a->code.out,
       "\x4d\x39\x40\xa9"   // ldp x13, x14, [x10]
       "\x2d\x39\x00\xa9"   // stp x13, x14, [x9]
       "\x4d\x09\x40\xf9"   // ldr x13, [x10, #16]
       "\x2d\x09\x00\xf9"   // str x13, [x9, #16]
       "\x4d\x19\x40\xb9"   // ldr w13, [x10, #24]
       "\x2d\x19\x00\xb9"   // str w13, [x9, #24]
       "\x4d\x39\x40\x79"   // ldrh w13, [x10, #28]
       "\x2d\x39\x00\x79"   // strh w13, [x9, #28]
       "\x4d\x79\x40\x39"   // ldrb w13, [x10, #30]
       "\x2d\x79\x00\x39"); // strb w13, [x9, #30]
    copy_bytes(a, 64);
    IS(a->code.out,
       "\x4d\x39\x40\xa9"   // ldp x13, x14, [x10]
       "\x2d\x39\x00\xa9"   // stp x13, x14, [x9]
       "\x4d\x39\x41\xa9"   // ldp x13, x14, [x10, #16]
       "\x2d\x39\x01\xa9"   // stp x13, x14, [x9, #16]
       "\x4d\x39\x42\xa9"   // ldp x13, x14, [x10, #32]
       "\x2d\x39\x02\xa9"   // stp x13, x14, [x9, #32]
       "\x4d\x39\x43\xa9"   // ldp x13, x14, [x10, #48]
       "\x2d\x39\x03\xa9"); // stp x13, x14, [x9, #48]
    copy_bytes(a, 65);
    IS(a->code.out,
       "\x8c\x00\x80\xd2"   // mov x12, #4
       "\x4d\x39\xc1\xa8"   // ldp x13, x14, [x10], #16
       "\x2d\x39\x81\xa8"   // stp x13, x14, [x9], #16
       "\x8c\x05\x00\xf1"   // subs x12, x12, #1
       "\xa1\xff\xff\x54"   // b.ne .-12
       "\x4d\x01\x40\x39"   // ldrb w13, [x10]
       "\x2d\x01\x00\x39"); // strb w13, [x9]
    copy_bytes(a, 95);
    IS(a->code.out,
       "\xac\x00\x80\xd2"   // mov x12, #5
       "\x4d\x39\xc1\xa8"   // ldp x13, x14, [x10], #16
       "\x2d\x39\x81\xa8"   // stp x13, x14, [x9], #16
       "\x8c\x05\x00\xf1"   // subs x12, x12, #1
       "\xa1\xff\xff\x54"   // b.ne .-12
       "\x4d\x01\x40\xf9"   // ldr x13, [x10]
       "\x2d\x01\x00\xf9"   // str x13, [x9]
       "\x4d\x09\x40\xb9"   // ldr w13, [x10, #8]
       "\x2d\x09\x00\xb9"   // str w13, [x9, #8]
       "\x4d\x19\x40\x79"   // ldrh w13, [x10, #12]
       "\x2d\x19\x00\x79"   // strh w13, [x9, #12]
       "\x4d\x39\x40\x39"   // ldrb w13, [x10, #14]
       "\x2d\x39\x00\x39"); // strb w13, [x9, #14]
    repeat_forward(a, 24);
    IS(a->code.out,
       "\x0c\x03\x80\xd2"   // mov x12, #24
       "\x4d\x15\x40\x38"   // ldrb w13, [x10], #1
       "\x2d\x15\x00\x38"   // strb w13, [x9], #1
       "\x8c\x05\x00\xf1"   // subs x12, x12, #1
       "\xa1\xff\xff\x54"); // b.ne .-12
    length(a, (Operand){.type = slice, .slot = NEAR, .field = &range});
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x40\xf9"   // ldr x0, [x9]
       "\x0c\x00\x82\xd2"   // mov x12, #4096
       "\xa9\x03\x0c\xcb"   // sub x9, x29, x12
       "\x21\x01\x40\xf9"   // ldr x1, [x9]
       "\x00\x00\x01\xcb"); // sub x0, x0, x1
    length(a, (Operand){.type = slice, .slot = NEAR, .field = &target});
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x05\x40\xf9"); // ldr x0, [x9, #8]
}
static void stack(Arm *a) {
    reserve_stack(a, 0);
    IS(a->code.out, "");
    reserve_stack(a, 16);
    IS(a->code.out,
       "\xff\x43\x00\xd1"   // sub sp, sp, #16
       "\xff\x03\x00\xf9"); // str xzr, [sp]
    reserve_stack(a, 8192 + 48);
    IS(a->code.out,
       "\x4c\x00\x80\xd2"   // mov x12, #2
       "\xff\x07\x40\xd1"   // sub sp, sp, #4096
       "\xff\x03\x00\xf9"   // str xzr, [sp]
       "\x8c\x05\x00\xf1"   // subs x12, x12, #1
       "\xa1\xff\xff\x54"   // b.ne .-12
       "\xff\xc3\x00\xd1"   // sub sp, sp, #48
       "\xff\x03\x00\xf9"); // str xzr, [sp]
    argument_slot(a, 2, 9);
    IS(a->code.out,
       "\xe9\x0b\x00\xf9"); // str x9, [sp, #16]
    argument_slot(a, 4095, 0);
    IS(a->code.out,
       "\xe0\xff\x3f\xf9"); // str x0, [sp, #32760]
    argument_slot(a, 4096, 9);
    IS(a->code.out,
       "\x0c\x00\x90\xd2"   // mov x12, #32768
       "\xe9\x6b\x2c\xf8"); // str x9, [sp, x12]
    prologue(a, a->code.function);
    IS(a->code.out,
       "\xfd\x7b\xbf\xa9"   // stp x29, x30, [sp, #-16]!
       "\xfd\x03\x00\x91"   // mov x29, sp
       "\x4c\x00\x80\xd2"   // mov x12, #2
       "\xff\x07\x40\xd1"   // sub sp, sp, #4096
       "\xff\x03\x00\xf9"   // str xzr, [sp]
       "\x8c\x05\x00\xf1"   // subs x12, x12, #1
       "\xa1\xff\xff\x54"); // b.ne .-12
    finish(a);
    IS(a->code.out,
       "\x00\x00\x80\xd2"   // mov x0, #0
       "\xbf\x03\x00\x91"   // mov sp, x29
       "\xfd\x7b\xc1\xa8"   // ldp x29, x30, [sp], #16
       "\xc0\x03\x5f\xd6"); // ret
}
static void operators(Arm *a) {
    calculated(a, V_ADD, "i7");
    IS(a->code.out,
       "\x00\x00\x01\xab"   // adds x0, x0, x1
       "\x07\x00\x00\x54"   // b.vc .
       "\xe2\x03\x00\xaa"   // mov x2, x0
       "\x00\x18\x40\x93"   // sbfx x0, x0, #0, #7
       "\x1f\x00\x02\xeb"   // cmp x0, x2
       "\x00\x00\x00\x54"); // b.eq .
    calculated(a, V_ADD, "u64");
    IS(a->code.out,
       "\x00\x00\x01\xab"   // adds x0, x0, x1
       "\x03\x00\x00\x54"); // b.lo .
    calculated(a, V_SUB, "i64");
    IS(a->code.out,
       "\x00\x00\x01\xeb"   // subs x0, x0, x1
       "\x07\x00\x00\x54"); // b.vc .
    calculated(a, V_SUB, "u7");
    IS(a->code.out,
       "\x00\x00\x01\xeb"   // subs x0, x0, x1
       "\x02\x00\x00\x54"   // b.hs .
       "\xe2\x03\x00\xaa"   // mov x2, x0
       "\x00\x18\x40\xd3"   // ubfx x0, x0, #0, #7
       "\x1f\x00\x02\xeb"   // cmp x0, x2
       "\x00\x00\x00\x54"); // b.eq .
    calculated(a, V_NEG, "i64");
    IS(a->code.out,
       "\xe0\x03\x00\xeb"   // negs x0, x0
       "\x07\x00\x00\x54"); // b.vc .
    calculated(a, V_MUL, "i64");
    IS(a->code.out,
       "\x03\x7c\x41\x9b"   // smulh x3, x0, x1
       "\x00\x7c\x01\x9b"   // mul x0, x0, x1
       "\x7f\xfc\x80\xeb"   // cmp x3, x0, asr #63
       "\x00\x00\x00\x54"); // b.eq .
    calculated(a, V_MUL, "u64");
    IS(a->code.out,
       "\x03\x7c\xc1\x9b"   // umulh x3, x0, x1
       "\x00\x7c\x01\x9b"   // mul x0, x0, x1
       "\x7f\x00\x00\xf1"   // cmp x3, #0
       "\x00\x00\x00\x54"); // b.eq .
    calculated(a, V_DIV, "i7");
    IS(a->code.out,
       "\x3f\x00\x00\xf1"   // cmp x1, #0
       "\x01\x00\x00\x54"   // b.ne .
       "\x02\xf8\x9f\xd2"   // movz x2, #0xffc0
       "\xe2\xff\xbf\xf2"   // movk x2, #0xffff, lsl #16
       "\xe2\xff\xdf\xf2"   // movk x2, #0xffff, lsl #32
       "\xe2\xff\xff\xf2"   // movk x2, #0xffff, lsl #48
       "\x3f\x04\x00\xb1"   // cmn x1, #1
       "\x00\x00\x42\xfa"   // ccmp x0, x2, #0, eq
       "\x01\x00\x00\x54"   // b.ne .
       "\x02\x0c\xc1\x9a"   // sdiv x2, x0, x1
       "\xe0\x03\x02\xaa"); // mov x0, x2
    calculated(a, V_DIV, "u64");
    IS(a->code.out,
       "\x3f\x00\x00\xf1"   // cmp x1, #0
       "\x01\x00\x00\x54"   // b.ne .
       "\x02\x08\xc1\x9a"   // udiv x2, x0, x1
       "\xe0\x03\x02\xaa"); // mov x0, x2
    calculated(a, V_REM, "i64");
    IS(a->code.out,
       "\x3f\x00\x00\xf1"   // cmp x1, #0
       "\x01\x00\x00\x54"   // b.ne .
       "\x02\x0c\xc1\x9a"   // sdiv x2, x0, x1
       "\x40\x80\x01\x9b"); // msub x0, x2, x1, x0
    calculated(a, V_REM, "u7");
    IS(a->code.out,
       "\x3f\x00\x00\xf1"   // cmp x1, #0
       "\x01\x00\x00\x54"   // b.ne .
       "\x02\x08\xc1\x9a"   // udiv x2, x0, x1
       "\x40\x80\x01\x9b"); // msub x0, x2, x1, x0
    calculated(a, V_NOT, "u7");
    IS(a->code.out,
       "\xe0\x03\x20\xaa"   // mvn x0, x0
       "\x00\x18\x40\xd3"); // ubfx x0, x0, #0, #7
    calculated(a, V_BIT_AND, "u64");
    IS(a->code.out,
       "\x00\x00\x01\x8a"); // and x0, x0, x1
    calculated(a, V_BIT_OR, "u64");
    IS(a->code.out,
       "\x00\x00\x01\xaa"); // orr x0, x0, x1
    calculated(a, V_BIT_XOR, "u64");
    IS(a->code.out,
       "\x00\x00\x01\xca"); // eor x0, x0, x1
    calculated(a, V_SHL, "u7");
    IS(a->code.out,
       "\x3f\x1c\x00\xf1"   // cmp x1, #7
       "\x03\x00\x00\x54"   // b.lo .
       "\x00\x20\xc1\x9a"   // lsl x0, x0, x1
       "\x00\x18\x40\xd3"); // ubfx x0, x0, #0, #7
    calculated(a, V_SHR, "i64");
    IS(a->code.out,
       "\x3f\x00\x01\xf1"   // cmp x1, #64
       "\x03\x00\x00\x54"   // b.lo .
       "\x00\x28\xc1\x9a"); // asr x0, x0, x1
    calculated(a, V_SHR, "u64");
    IS(a->code.out,
       "\x3f\x00\x01\xf1"   // cmp x1, #64
       "\x03\x00\x00\x54"   // b.lo .
       "\x00\x24\xc1\x9a"); // lsr x0, x0, x1
    calculated(a, V_EQ, "i64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x17\x9f\x9a"); // cset x0, eq
    calculated(a, V_EQ, "u64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x17\x9f\x9a"); // cset x0, eq
    calculated(a, V_EQ, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\xe0\x17\x9f\x9a"); // cset x0, eq
    calculated(a, V_NE, "i64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x07\x9f\x9a"); // cset x0, ne
    calculated(a, V_NE, "u64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x07\x9f\x9a"); // cset x0, ne
    calculated(a, V_NE, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\xe0\x07\x9f\x9a"); // cset x0, ne
    calculated(a, V_LT, "i64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\xa7\x9f\x9a"); // cset x0, lt
    calculated(a, V_LT, "u64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x27\x9f\x9a"); // cset x0, lo
    calculated(a, V_LT, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\xe0\x57\x9f\x9a"); // cset x0, mi
    calculated(a, V_LE, "i64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\xc7\x9f\x9a"); // cset x0, le
    calculated(a, V_LE, "u64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x87\x9f\x9a"); // cset x0, ls
    calculated(a, V_LE, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\xe0\x87\x9f\x9a"); // cset x0, ls
    calculated(a, V_GT, "i64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\xd7\x9f\x9a"); // cset x0, gt
    calculated(a, V_GT, "u64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x97\x9f\x9a"); // cset x0, hi
    calculated(a, V_GT, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\xe0\xd7\x9f\x9a"); // cset x0, gt
    calculated(a, V_GE, "i64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\xb7\x9f\x9a"); // cset x0, ge
    calculated(a, V_GE, "u64");
    IS(a->code.out,
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x37\x9f\x9a"); // cset x0, hs
    calculated(a, V_GE, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\xe0\xb7\x9f\x9a"); // cset x0, ge
    calculated(a, V_ADD, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x21\x00\xe7\x1e"   // fmov h1,w1
       "\x00\x28\xe1\x1e"   // fadd h0,h0,h1
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    calculated(a, V_SUB, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x21\x00\xe7\x1e"   // fmov h1,w1
       "\x00\x38\xe1\x1e"   // fsub h0,h0,h1
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    calculated(a, V_MUL, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x21\x00\xe7\x1e"   // fmov h1,w1
       "\x00\x08\xe1\x1e"   // fmul h0,h0,h1
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    calculated(a, V_DIV, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x21\x00\xe7\x1e"   // fmov h1,w1
       "\x00\x18\xe1\x1e"   // fdiv h0,h0,h1
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    built_in(a, FLOOR, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x00\x40\xe5\x1e"   // frintm h0,h0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    built_in(a, CEIL, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x00\xc0\xe4\x1e"   // frintp h0,h0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    built_in(a, TRUNC, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x00\xc0\xe5\x1e"   // frintz h0,h0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    built_in(a, SQUARE_ROOT, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x00\xc0\xe1\x1e"   // fsqrt h0,h0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    calculated(a, V_NEG, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x00\x40\xe1\x1e"   // fneg h0,h0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    calculated(a, V_EQ, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x21\x00\xe7\x1e"   // fmov h1,w1
       "\x00\x20\xe1\x1e"   // fcmp h0,h1
       "\xe0\x17\x9f\x9a"); // cset x0,eq
    built_in(a, MUL_ADD, "f16");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x21\x00\xe7\x1e"   // fmov h1,w1
       "\x42\x00\xe7\x1e"   // fmov h2,w2
       "\x00\x08\xc1\x1f"   // fmadd h0,h0,h1,h2
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    converted(a, EXACT, "f16", "f32");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x00\x40\xe2\x1e"   // fcvt s0,h0
       "\x00\x00\x26\x1e"); // fmov w0,s0
    converted(a, EXACT, "f16", "f64");
    IS(a->code.out,
       "\x00\x00\xe7\x1e"   // fmov h0,w0
       "\x00\xc0\xe2\x1e"   // fcvt d0,h0
       "\x00\x00\x66\x9e"); // fmov x0,d0
    converted(a, EXACT, "f32", "f16");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0,w0
       "\x01\x78\x00\x12"   // and w1,w0,#0x7fffffff
       "\x02\x00\x9e\xd2"   // movz x2,#0xf000
       "\xe2\xef\xa8\xf2"   // movk x2,#0x477f,lsl #16
       "\x3f\x00\x02\xeb"   // cmp x1,x2
       "\x02\xf0\xaf\xd2"   // movz x2,#0x7f80,lsl #16
       "\x22\x20\x42\xfa"   // ccmp x1,x2,#2,hs
       "\x02\x00\x00\x54"   // b.hs #0
       "\x00\xc0\x23\x1e"   // fcvt h0,s0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    converted(a, EXACT, "f64", "f16");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0,x0
       "\x01\xf8\x40\x92"   // and x1,x0,#0x7fffffffffffffff
       "\x02\xc0\xdf\xd2"   // movz x2,#0xfe00,lsl #32
       "\xe2\x1d\xe8\xf2"   // movk x2,#0x40ef,lsl #48
       "\x3f\x00\x02\xeb"   // cmp x1,x2
       "\x02\xfe\xef\xd2"   // movz x2,#0x7ff0,lsl #48
       "\x22\x20\x42\xfa"   // ccmp x1,x2,#2,hs
       "\x02\x00\x00\x54"   // b.hs #0
       "\x00\xc0\x63\x1e"   // fcvt h0,d0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    converted(a, EXACT, "i64", "f16");
    IS(a->code.out,
       "\xe1\xfd\x9f\xd2"   // mov x1,#65519
       "\x01\x00\x01\x8b"   // add x1,x0,x1
       "\xc2\xfb\x9f\xd2"   // movz x2,#65502
       "\x22\x00\xa0\xf2"   // movk x2,#1,lsl #16
       "\x3f\x00\x02\xeb"   // cmp x1,x2
       "\x09\x00\x00\x54"   // b.ls #0
       "\x00\x00\xe2\x9e"   // scvtf h0,x0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    converted(a, EXACT, "u64", "f16");
    IS(a->code.out,
       "\xe1\xfd\x9f\xd2"   // mov x1,#65519
       "\x1f\x00\x01\xeb"   // cmp x0,x1
       "\x09\x00\x00\x54"   // b.ls #0
       "\x00\x00\xe3\x9e"   // ucvtf h0,x0
       "\x00\x00\xe6\x1e"); // fmov w0,h0
    calculated(a, V_EQ, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x21\x00\x27\x1e"   // fmov s1, w1
       "\x00\x20\x21\x1e"   // fcmp s0, s1
       "\xe0\x17\x9f\x9a"); // cset x0, eq
    calculated(a, V_NEG, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x00\x40\x21\x1e"   // fneg s0, s0
       "\x00\x00\x26\x1e"); // fmov w0, s0
    calculated(a, V_NEG, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x00\x40\x61\x1e"   // fneg d0, d0
       "\x00\x00\x66\x9e"); // fmov x0, d0
    calculated(a, V_ADD, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x21\x00\x27\x1e"   // fmov s1, w1
       "\x00\x28\x21\x1e"   // fadd s0, s0, s1
       "\x00\x00\x26\x1e"); // fmov w0, s0
    calculated(a, V_ADD, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x28\x61\x1e"   // fadd d0, d0, d1
       "\x00\x00\x66\x9e"); // fmov x0, d0
    calculated(a, V_SUB, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x21\x00\x27\x1e"   // fmov s1, w1
       "\x00\x38\x21\x1e"   // fsub s0, s0, s1
       "\x00\x00\x26\x1e"); // fmov w0, s0
    calculated(a, V_SUB, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x38\x61\x1e"   // fsub d0, d0, d1
       "\x00\x00\x66\x9e"); // fmov x0, d0
    calculated(a, V_MUL, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x21\x00\x27\x1e"   // fmov s1, w1
       "\x00\x08\x21\x1e"   // fmul s0, s0, s1
       "\x00\x00\x26\x1e"); // fmov w0, s0
    calculated(a, V_MUL, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x08\x61\x1e"   // fmul d0, d0, d1
       "\x00\x00\x66\x9e"); // fmov x0, d0
    calculated(a, V_DIV, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x21\x00\x27\x1e"   // fmov s1, w1
       "\x00\x18\x21\x1e"   // fdiv s0, s0, s1
       "\x00\x00\x26\x1e"); // fmov w0, s0
    calculated(a, V_DIV, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x18\x61\x1e"   // fdiv d0, d0, d1
       "\x00\x00\x66\x9e"); // fmov x0, d0
}
static void built_ins(Arm *a) {
    built_in(a, WRAP_ADD, "i7");
    IS(a->code.out,
       "\x00\x00\x01\x8b"   // add x0, x0, x1
       "\x00\x18\x40\x93"); // sbfx x0, x0, #0, #7
    built_in(a, WRAP_SUB, "u64");
    IS(a->code.out,
       "\x00\x00\x01\xcb"); // sub x0, x0, x1
    built_in(a, WRAP_MUL, "u64");
    IS(a->code.out,
       "\x00\x7c\x01\x9b"); // mul x0, x0, x1
    built_in(a, COUNT_ONES, "u64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x00\x58\x20\x0e"   // cnt v0.8b, v0.8b
       "\x00\xb8\x31\x0e"   // addv b0, v0.8b
       "\x00\x3c\x01\x0e"); // umov w0, v0.b[0]
    built_in(a, LEADING_ZEROS, "i7");
    IS(a->code.out,
       "\x00\x18\x40\xd3"   // ubfx x0, x0, #0, #7
       "\x00\x10\xc0\xda"   // clz x0, x0
       "\x00\xe4\x00\xd1"); // sub x0, x0, #57
    built_in(a, LEADING_ZEROS, "u7");
    IS(a->code.out,
       "\x00\x10\xc0\xda"   // clz x0, x0
       "\x00\xe4\x00\xd1"); // sub x0, x0, #57
    built_in(a, TRAILING_ZEROS, "u7");
    IS(a->code.out,
       "\x01\x10\x80\xd2"   // mov x1, #128
       "\x00\x00\x01\xaa"   // orr x0, x0, x1
       "\x00\x00\xc0\xda"   // rbit x0, x0
       "\x00\x10\xc0\xda"); // clz x0, x0
    built_in(a, TRAILING_ZEROS, "u64");
    IS(a->code.out,
       "\x00\x00\xc0\xda"   // rbit x0, x0
       "\x00\x10\xc0\xda"); // clz x0, x0
    built_in(a, SQUARE_ROOT, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x00\xc0\x21\x1e"   // fsqrt s0, s0
       "\x00\x00\x26\x1e"); // fmov w0, s0
    built_in(a, SQUARE_ROOT, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x00\xc0\x61\x1e"   // fsqrt d0, d0
       "\x00\x00\x66\x9e"); // fmov x0, d0
    built_in(a, FLOOR, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x00\x40\x25\x1e"   // frintm s0, s0
       "\x00\x00\x26\x1e"); // fmov w0, s0
    built_in(a, FLOOR, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x00\x40\x65\x1e"   // frintm d0, d0
       "\x00\x00\x66\x9e"); // fmov x0, d0
    built_in(a, CEIL, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x00\xc0\x24\x1e"   // frintp s0, s0
       "\x00\x00\x26\x1e"); // fmov w0, s0
    built_in(a, CEIL, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x00\xc0\x64\x1e"   // frintp d0, d0
       "\x00\x00\x66\x9e"); // fmov x0, d0
    built_in(a, TRUNC, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x00\xc0\x25\x1e"   // frintz s0, s0
       "\x00\x00\x26\x1e"); // fmov w0, s0
    built_in(a, TRUNC, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x00\xc0\x65\x1e"   // frintz d0, d0
       "\x00\x00\x66\x9e"); // fmov x0, d0
    built_in(a, MUL_ADD, "f32");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x21\x00\x27\x1e"   // fmov s1, w1
       "\x42\x00\x27\x1e"   // fmov s2, w2
       "\x00\x08\x01\x1f"   // fmadd s0, s0, s1, s2
       "\x00\x00\x26\x1e"); // fmov w0, s0
    built_in(a, MUL_ADD, "f64");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x42\x00\x67\x9e"   // fmov d2, x2
       "\x00\x08\x41\x1f"   // fmadd d0, d0, d1, d2
       "\x00\x00\x66\x9e"); // fmov x0, d0
}
static void conversions(Arm *a) {
    converted(a, WRAPPING, "u64", "i7");
    IS(a->code.out,
       "\x00\x18\x40\x93"); // sbfx x0, x0, #0, #7
    converted(a, EXACT, "u64", "char");
    IS(a->code.out,
       "\xe1\xff\x9f\xd2"   // movz x1, #0xffff
       "\x01\x02\xa0\xf2"   // movk x1, #0x10, lsl #16
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\x09\x00\x00\x54"   // b.ls .
       "\x01\x00\x9b\xd2"   // mov x1, #0xd800
       "\x02\x00\x9c\xd2"   // mov x2, #0xe000
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\x02\x20\x42\xfa"   // ccmp x0, x2, #2, hs
       "\x02\x00\x00\x54"); // b.hs .
    converted(a, EXACT, "i64", "u7");
    IS(a->code.out,
       "\x1f\x00\x00\xf1"   // cmp x0, #0
       "\x05\x00\x00\x54"   // b.pl .
       "\xe2\x03\x00\xaa"   // mov x2, x0
       "\x00\x18\x40\xd3"   // ubfx x0, x0, #0, #7
       "\x1f\x00\x02\xeb"   // cmp x0, x2
       "\x00\x00\x00\x54"); // b.eq .
    converted(a, EXACT, "i64", "i7");
    IS(a->code.out,
       "\xe2\x03\x00\xaa"   // mov x2, x0
       "\x00\x18\x40\x93"   // sbfx x0, x0, #0, #7
       "\x1f\x00\x02\xeb"   // cmp x0, x2
       "\x00\x00\x00\x54"); // b.eq .
    converted(a, EXACT, "u64", "i64");
    IS(a->code.out,
       "\x1f\x00\x00\xf1"   // cmp x0, #0
       "\x05\x00\x00\x54"); // b.pl .
    converted(a, EXACT, "i64", "f32");
    IS(a->code.out,
       "\x00\x00\x22\x9e"   // scvtf s0, x0
       "\x00\x00\x26\x1e"); // fmov w0, s0
    converted(a, EXACT, "i64", "f64");
    IS(a->code.out,
       "\x00\x00\x62\x9e"   // scvtf d0, x0
       "\x00\x00\x66\x9e"); // fmov x0, d0
    converted(a, EXACT, "u64", "f32");
    IS(a->code.out,
       "\x00\x00\x23\x9e"   // ucvtf s0, x0
       "\x00\x00\x26\x1e"); // fmov w0, s0
    converted(a, EXACT, "u64", "f64");
    IS(a->code.out,
       "\x00\x00\x63\x9e"   // ucvtf d0, x0
       "\x00\x00\x66\x9e"); // fmov x0, d0
    converted(a, EXACT, "f32", "f64");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x00\xc0\x22\x1e"   // fcvt d0, s0
       "\x00\x00\x66\x9e"); // fmov x0, d0
    converted(a, EXACT, "f64", "f32");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x01\xf8\x40\x92"   // and x1, x0, #0x7fffffffffffffff
       "\x02\x00\xbe\xd2"   // movz x2, #61440, lsl #16
       "\xe2\xff\xdf\xf2"   // movk x2, #65535, lsl #32
       "\xe2\xfd\xe8\xf2"   // movk x2, #18415, lsl #48
       "\x3f\x00\x02\xeb"   // cmp x1, x2
       "\x02\xfe\xef\xd2"   // movz x2, #32752, lsl #48
       "\x22\x20\x42\xfa"   // ccmp x1, x2, #2, hs
       "\x02\x00\x00\x54"   // b.hs .
       "\x00\x40\x62\x1e"   // fcvt s0, d0
       "\x00\x00\x26\x1e"); // fmov w0, s0
    converted(a, EXACT, "f32", "i64");
    IS(a->code.out,
       "\x00\x00\x27\x1e"   // fmov s0, w0
       "\x00\xc0\x22\x1e"   // fcvt d0, s0
       "\x01\x7c\xf8\xd2"   // movz x1, #50144, lsl #48
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\x0a\x00\x00\x54"   // b.ge .
       "\x01\x7c\xe8\xd2"   // movz x1, #17376, lsl #48
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\x0b\x00\x00\x54"   // b.lt .
       "\x00\x00\x78\x9e"); // fcvtzs x0, d0
    converted(a, EXACT, "f64", "u7");
    IS(a->code.out,
       "\x00\x00\x67\x9e"   // fmov d0, x0
       "\x01\xfe\xf7\xd2"   // movz x1, #49136, lsl #48
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\x0c\x00\x00\x54"   // b.gt .
       "\x01\x7e\xe8\xd2"   // movz x1, #17392, lsl #48
       "\x21\x00\x67\x9e"   // fmov d1, x1
       "\x00\x20\x61\x1e"   // fcmp d0, d1
       "\x0b\x00\x00\x54"   // b.lt .
       "\x00\x00\x79\x9e"   // fcvtzu x0, d0
       "\xe2\x03\x00\xaa"   // mov x2, x0
       "\x00\x18\x40\xd3"   // ubfx x0, x0, #0, #7
       "\x1f\x00\x02\xeb"   // cmp x0, x2
       "\x00\x00\x00\x54"); // b.eq .
    converted(a, FITS, "i64", "i7");
    IS(a->code.out,
       "\x28\x00\x80\xd2"   // mov x8, #1
       "\xe2\x03\x00\xaa"   // mov x2, x0
       "\x00\x18\x40\x93"   // sbfx x0, x0, #0, #7
       "\x1f\x00\x02\xeb"   // cmp x0, x2
       "\xe8\x13\x88\x1a"   // csel w8, wzr, w8, ne
       "\xe0\x03\x08\xaa"); // mov x0, x8
}
static void the_system(Arm *a) {
    service(a, 0);
    IS(a->code.out,
       "\xc8\x0b\x80\xd2"   // mov x8, #94
       "\x01\x00\x00\xd4"); // svc #0
    service(a, 1);
    IS(a->code.out,
       "\x08\x08\x80\xd2"   // mov x8, #64
       "\x01\x00\x00\xd4"); // svc #0
    linux_syscall(a, NULL);
    IS(a->code.out,
       "\xe8\x03\x40\xf9"   // ldr x8, [sp]
       "\xe0\x87\x40\xa9"   // ldp x0, x1, [sp, #8]
       "\xe2\x8f\x41\xa9"   // ldp x2, x3, [sp, #24]
       "\xe4\x97\x42\xa9"   // ldp x4, x5, [sp, #40]
       "\x01\x00\x00\xd4"   // svc #0
       "\xc0\x03\x5f\xd6"); // ret
    arm_atomic(a, ATOMIC_LOAD);
    IS(a->code.out,
       "\xe9\x03\x40\xf9"   // ldr x9, [sp]
       "\x20\xfd\xdf\xc8"); // ldar x0, [x9]
    arm_atomic(a, ATOMIC_STORE);
    IS(a->code.out,
       "\xe9\x07\x40\xa9"   // ldp x9, x1, [sp]
       "\x21\xfd\x9f\xc8"); // stlr x1, [x9]
    arm_atomic(a, ATOMIC_LOAD_POINTER);
    IS(a->code.out,
       "\xea\x27\x40\xa9"   // ldp x10, x9, [sp]
       "\x20\xfd\xdf\xc8"   // ldar x0, [x9]
       "\x40\x01\x00\xf9"); // str x0, [x10]
    arm_atomic(a, ATOMIC_STORE_POINTER);
    IS(a->code.out,
       "\xe9\x07\x40\xa9"   // ldp x9, x1, [sp]
       "\x21\x00\x40\xf9"   // ldr x1, [x1]
       "\x21\xfd\x9f\xc8"); // stlr x1, [x9]
    arm_atomic(a, ATOMIC_SWAP);
    IS(a->code.out,
       "\xe9\x07\x40\xa9"   // ldp x9, x1, [sp]
       "\x20\xfd\x5f\xc8"   // ldaxr x0, [x9]
       "\x21\xfd\x03\xc8"   // stlxr w3, x1, [x9]
       "\xc3\xff\xff\x35"); // cbnz w3, .-8
    arm_atomic(a, ATOMIC_COMPARE_SWAP);
    IS(a->code.out,
       "\xe9\x07\x40\xa9"   // ldp x9, x1, [sp]
       "\xe2\x0b\x40\xf9"   // ldr x2, [sp, #16]
       "\x20\xfd\x5f\xc8"   // ldaxr x0, [x9]
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\x81\x00\x00\x54"   // b.ne .+16
       "\x22\xfd\x03\xc8"   // stlxr w3, x2, [x9]
       "\x83\xff\xff\x35"   // cbnz w3, .-16
       "\xc0\x03\x5f\xd6"   // ret
       "\x5f\x3f\x03\xd5"); // clrex
}
static void panics(Arm *a) {
    arm_trap(a, &(Instruction){.kind = ASSERT_VALUE}, VS, FINISH_PANIC);
    IS(a->code.out,
       "\x87\x01\x00\x54"   // b.vc .+48
       "\x40\x00\x80\xd2"   // mov x0, #2
       "\x00\x00\x00\x00"   // .word 0
       "\x00\x00\x00\x00"   // .word 0
       "\x22\x00\x80\xd2"   // mov x2, #1
       "\x02\x00\xa0\xf2"   // movk x2, #0, lsl #16
       "\x08\x08\x80\xd2"   // mov x8, #64
       "\x01\x00\x00\xd4"   // svc #0
       "\xa0\x0c\x80\xd2"   // mov x0, #101
       "\xc8\x0b\x80\xd2"   // mov x8, #94
       "\x01\x00\x00\xd4"   // svc #0
       "\x0a\x00\x00\x00"); // .word 10
}
static void instructions(Arm *a, const Samples *samples) {
    emit(a, &samples->add);
    IS(a->code.out,
       "\x01\x00\x80\xd2"   // mov x1, #0
       "\x00\x00\x80\xd2"   // mov x0, #0
       "\x02\x80\x80\xd2"   // mov x2, #1024
       "\x20\x00\x02\x9b"); // madd x0, x1, x2, x0
    emit(a, &samples->subtract);
    IS(a->code.out,
       "\x01\x00\x80\xd2"   // mov x1, #0
       "\x00\x00\x80\xd2"   // mov x0, #0
       "\x02\x80\x80\xd2"   // mov x2, #1024
       "\x20\x80\x02\x9b"); // msub x0, x1, x2, x0
    emit(a, &samples->distance);
    IS(a->code.out,
       "\x01\x00\x80\xd2"   // mov x1, #0
       "\x00\x00\x80\xd2"   // mov x0, #0
       "\x02\x80\x80\xd2"   // mov x2, #1024
       "\x00\x00\x01\xcb"   // sub x0, x0, x1
       "\x00\x0c\xc2\x9a"); // sdiv x0, x0, x2
    emit(a, &samples->first_of_two);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x40\x39"   // ldrb w0, [x9]
       "\x41\x00\x80\xd2"   // mov x1, #2
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x17\x9f\x9a"); // cset x0, eq
    emit(a, &samples->last_of_two);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x40\x39"   // ldrb w0, [x9]
       "\x41\x00\x80\xd2"   // mov x1, #2
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\xe0\x07\x9f\x9a"); // cset x0, ne
    emit(a, &samples->first_of_many);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x40\x39"   // ldrb w0, [x9]
       "\x41\x00\x80\xd2"   // mov x1, #2
       "\x00\x00\x01\xcb"   // sub x0, x0, x1
       "\x21\x08\x80\xd2"   // mov x1, #65
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\x00\x30\x81\x9a"   // csel x0, x0, x1, lo
       "\x21\x00\x80\xd2"   // mov x1, #1
       "\x00\x00\x01\x8b"   // add x0, x0, x1
       "\x41\x08\x80\xd2"   // mov x1, #66
       "\x02\x00\x01\xeb"   // subs x2, x0, x1
       "\x40\x20\x80\x9a"); // csel x0, x2, x0, hs
    emit(a, &samples->upcast);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x40\xf9"   // ldr x0, [x9]
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x2a\x05\x40\xf9"   // ldr x10, [x9, #8]
       "\x0c\x05\x80\xd2"   // mov x12, #40
       "\x4c\x69\x6c\xf8"   // ldr x12, [x10, x12]
       "\x40\x01\x0c\x8b"); // add x0, x10, x12
    emit(a, &samples->address);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\xe0\x03\x09\xaa"); // mov x0, x9
    emit(a, &samples->copy);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\xea\x03\x09\xaa"   // mov x10, x9
       "\x0c\x00\x82\xd2"   // mov x12, #4096
       "\xa9\x03\x0c\xcb"   // sub x9, x29, x12
       "\x0c\x08\x80\xd2"   // mov x12, #64
       "\x4d\x39\xc1\xa8"   // ldp x13, x14, [x10], #16
       "\x2d\x39\x81\xa8"   // stp x13, x14, [x9], #16
       "\x8c\x05\x00\xf1"   // subs x12, x12, #1
       "\xa1\xff\xff\x54"); // b.ne .-12
    emit(a, &samples->same_text);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x40\xf9"   // ldr x0, [x9]
       "\x21\x05\x40\xf9"   // ldr x1, [x9, #8]
       "\x0c\x00\x82\xd2"   // mov x12, #4096
       "\xa9\x03\x0c\xcb"   // sub x9, x29, x12
       "\x22\x01\x40\xf9"   // ldr x2, [x9]
       "\x23\x05\x40\xf9"   // ldr x3, [x9, #8]
       "\x3f\x00\x03\xeb"   // cmp x1, x3
       "\x21\x01\x00\x54"   // b.ne .+36
       "\x3f\x00\x00\xf1"   // cmp x1, #0
       "\xe0\x00\x00\x54"   // b.eq .+28
       "\x04\x14\x40\x38"   // ldrb w4, [x0], #1
       "\x45\x14\x40\x38"   // ldrb w5, [x2], #1
       "\x9f\x00\x05\x6b"   // cmp w4, w5
       "\x61\x00\x00\x54"   // b.ne .+12
       "\x21\x04\x00\xf1"   // subs x1, x1, #1
       "\x61\xff\xff\x54"   // b.ne .-20
       "\xe0\x17\x9f\x9a"); // cset x0, eq
    emit(a, &samples->select);
    IS(a->code.out,
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x40\xf9"   // ldr x0, [x9]
       "\x01\x00\x80\xd2"   // mov x1, #0
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\x41\x00\x00\x54"   // b.ne .+8
       "\x00\x00\x00\x00"   // b target
       "\xa1\x00\x80\xd2"   // mov x1, #5
       "\x1f\x00\x01\xeb"   // cmp x0, x1
       "\x41\x00\x00\x54"   // b.ne .+8
       "\x00\x00\x00\x00"   // b target
       "\x00\x00\x00\x00"); // b target
    emit(a, &samples->external);
    IS(a->code.out,
       "\xff\x83\x00\xd1"   // sub sp, sp, #32
       "\xff\x03\x00\xf9"   // str xzr,[sp]
       "\x0a\x00\x80\xd2"   // mov x10,#0
       "\x0c\x01\x80\xd2"   // mov x12,#8
       "\xea\x6b\x2c\xf8"   // str x10,[sp,x12]
       "\xea\x00\x80\xd2"   // mov x10,#7
       "\x0c\x02\x80\xd2"   // mov x12,#16
       "\xea\x6b\x2c\xf8"   // str x10,[sp,x12]
       "\x0c\x01\x80\xd2"   // mov x12,#8
       "\xe0\x6b\x6c\xfc"   // ldr d0,[sp,x12]
       "\x0c\x02\x80\xd2"   // mov x12,#16
       "\xe0\x6b\x6c\xf8"   // ldr x0,[sp,x12]
       "\x00\x00\x00\x00"   // bl callee
       "\x0c\x04\x80\xd2"   // mov x12,#32
       "\xff\x63\x2c\x8b"   // add sp,sp,x12
       "\x00\x00\x00\x00"); // b target
    const CRegister regs[] = {{.index = 1, .kind = C_FLOAT, .width = 4, .offset = 8},
                              {.index = 3, .kind = C_INTEGER, .width = 8, .offset = 16}};
    transfer_registers(a, regs, 2, TO_REGISTERS);
    IS(a->code.out,
       "\x0c\x01\x80\xd2"   // mov x12,#8
       "\xe1\x6b\x6c\xbc"   // ldr s1,[sp,x12]
       "\x0c\x02\x80\xd2"   // mov x12,#16
       "\xe3\x6b\x6c\xf8"); // ldr x3,[sp,x12]
    transfer_registers(a, regs, 2, FROM_REGISTERS);
    IS(a->code.out,
       "\x0c\x01\x80\xd2"   // mov x12,#8
       "\xe1\x6b\x2c\xbc"   // str s1,[sp,x12]
       "\x0c\x02\x80\xd2"   // mov x12,#16
       "\xe3\x6b\x2c\xf8"); // str x3,[sp,x12]
    emit(a, &samples->method);
    IS(a->code.out,
       "\xff\x43\x00\xd1"   // sub sp, sp, #16
       "\xff\x03\x00\xf9"   // str xzr, [sp]
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x20\x01\x40\xf9"   // ldr x0, [x9]
       "\xe0\x03\x00\xf9"   // str x0, [sp]
       "\xa9\xff\x3f\xd1"   // sub x9, x29, #4095
       "\x2a\x05\x40\xf9"   // ldr x10, [x9, #8]
       "\x0c\x05\x80\xd2"   // mov x12, #40
       "\x4c\x69\x6c\xf8"   // ldr x12, [x10, x12]
       "\x4c\x01\x0c\x8b"   // add x12, x10, x12
       "\x80\x01\x3f\xd6"   // blr x12
       "\x0c\x02\x80\xd2"   // mov x12, #16
       "\xff\x63\x2c\x8b"   // add sp, sp, x12
       "\x00\x00\x00\x00"); // b target
}
static void starts(Arm *a) {
    check_processor(a);
    IS(a->code.out,
       "\xeb\x03\x40\xf9"   // ldr x11,[sp]
       "\xec\x43\x00\x91"   // add x12,sp,#16
       "\x8c\x0d\x0b\x8b"   // add x12,x12,x11,lsl #3
       "\x8b\x85\x40\xf8"   // ldr x11,[x12],#8
       "\xeb\xff\xff\xb5"   // cbnz x11,environment
       "\x0d\x00\x80\xd2"   // mov x13,#0
       "\x0e\x00\x80\xd2"   // mov x14,#0
       "\x8b\x3d\xc1\xa8"   // ldp x11,x15,[x12],#16
       "\xcb\x00\x00\xb4"   // cbz x11,checked
       "\x7f\x19\x00\xf1"   // cmp x11,#6
       "\xed\x01\x8d\x9a"   // csel x13,x15,x13,eq
       "\x7f\x41\x00\xf1"   // cmp x11,#16
       "\xee\x01\x8e\x9a"   // csel x14,x15,x14,eq
       "\xfa\xff\xff\x17"   // b aux
       "\x0b\xe3\x80\xd2"   // mov x11,#0x718
       "\xce\x01\x0b\x8a"   // and x14,x14,x11
       "\x7f\x01\x0e\xeb"); // cmp x11,x14
    move_data(a);
    IS(a->code.out,
       "\x0d\x05\x00\xb4"   // cbz x13,missing
       "\x2a\x01\x40\xf9"   // ldr x10,[x9]
       "\x2a\x01\x0a\xcb"   // sub x10,x9,x10
       "\x2e\x85\x40\xa9"   // ldp x14,x1,[x9,#8]
       "\x4e\x01\x0e\x8b"   // add x14,x10,x14
       "\x21\x00\x0e\x8b"   // add x1,x1,x14
       "\xed\x03\x0d\xcb"   // neg x13,x13
       "\xce\x01\x0d\x8a"   // and x14,x14,x13
       "\x21\x00\x0e\xcb"   // sub x1,x1,x14
       "\xe0\x03\x0e\xaa"   // mov x0,x14
       "\x62\x00\x80\xd2"   // mov x2,#3
       "\x48\x1c\x80\xd2"   // mov x8,#226
       "\x01\x00\x00\xd4"   // svc #0
       "\x20\x03\x00\xb5"   // cbnz x0,failed
       "\x2d\x0d\x40\xf9"   // ldr x13,[x9,#24]
       "\x29\x81\x00\x91"   // add x9,x9,#32
       "\x2f\x85\x40\xf8"   // ldr x15,[x9],#8
       "\xcf\x00\x00\x37"   // tbnz x15,#0,bitmap
       "\x4b\x01\x0f\x8b"   // add x11,x10,x15
       "\x6c\x01\x40\xf9"   // ldr x12,[x11]
       "\x8c\x01\x0a\x8b"   // add x12,x12,x10
       "\x6c\x85\x00\xf8"   // str x12,[x11],#8
       "\x0a\x00\x00\x14"   // b next
       "\xf0\x07\x80\xd2"   // mov x16,#63
       "\xef\xfd\x41\xd3"   // lsr x15,x15,#1
       "\x8f\x00\x00\x36"   // tbz x15,#0,skip
       "\x6c\x01\x40\xf9"   // ldr x12,[x11]
       "\x8c\x01\x0a\x8b"   // add x12,x12,x10
       "\x6c\x01\x00\xf9"   // str x12,[x11]
       "\x6b\x21\x00\x91"   // add x11,x11,#8
       "\x10\x06\x00\xf1"   // subs x16,x16,#1
       "\x21\xff\xff\x54"   // b.ne bit
       "\xad\x05\x00\xf1"   // subs x13,x13,#1
       "\xe1\xfd\xff\x54"   // b.ne relocation
       "\xe0\x03\x0e\xaa"   // mov x0,x14
       "\x22\x00\x80\xd2"   // mov x2,#1
       "\x48\x1c\x80\xd2"   // mov x8,#226
       "\x01\x00\x00\xd4"   // svc #0
       "\x1f\x00\x00\xf1"   // cmp x0,#0
       "\x02\x00\x00\x14"   // b done
       "\xbf\x05\x00\xf1"); // cmp x13,#1
    Function runtime = {.arity = 1, .result = {.kind = UNIT}};
    const Link link = {.checked = checked_with(a->code.out->arena, on_linux, &runtime)};
    a->code.link = &link;
    runtime.intrinsic = SIGNAL_RETURN;
    (void)primitive_body(a, &runtime);
    IS(a->code.out,
       "\x40\x00\x00\x10"   // adr x0,#8
       "\xc0\x03\x5f\xd6"   // ret
       "\x68\x11\x80\xd2"   // mov x8,#139
       "\x01\x00\x00\xd4"   // svc #0
       "\x00\x00\x20\xd4"); // brk #0
    runtime.intrinsic = FAULT_ENTRY;
    (void)primitive_body(a, &runtime);
    IS(a->code.out,
       "\x40\x00\x00\x10"   // adr x0,#8
       "\xc0\x03\x5f\xd6"   // ret
       "\xfd\x7b\xbf\xa9"   // stp x29,x30,[sp,#-16]!
       "\xfd\x03\x00\x91"   // mov x29,sp
       "\xe1\x0b\xbf\xa9"   // stp x1,x2,[sp,#-16]!
       "\x00\x00\x00\x00"   // bl runtime
       "\xbf\x03\x00\x91"   // mov sp,x29
       "\xfd\x7b\xc1\xa8"   // ldp x29,x30,[sp],#16
       "\xc0\x03\x5f\xd6"); // ret
    startup(a);
    IS(a->code.out,
       "\xe0\x03\x40\xf9"   // ldr x0, [sp]
       "\xe1\x23\x00\x91"   // add x1, sp, #8
       "\x22\x0c\x00\x8b"   // add x2, x1, x0, lsl #3
       "\x42\x20\x00\x91"   // add x2, x2, #8
       "\x00\x00\x00\x00"   // adrp x9, state
       "\x00\x00\x00\x00"   // add x9, x9, :lo12:state
       "\x20\x01\x00\xb9"   // str w0, [x9]
       "\x21\x89\x00\xa9"   // stp x1, x2, [x9, #8]
       "\x00\x00\x00\x00"   // bl entry
       "\xc8\x0b\x80\xd2"   // mov x8, #94
       "\x01\x00\x00\xd4"); // svc #0
    heap_call(a, &runtime, &runtime);
    IS(a->code.out,
       "\xfd\x7b\xbf\xa9"   // stp x29, x30, [sp, #-16]!
       "\xfd\x03\x00\x91"   // mov x29, sp
       "\xff\x43\x00\xd1"   // sub sp, sp, #16
       "\xff\x03\x00\xf9"   // str xzr, [sp]
       "\x00\x00\x00\x00"   // adrp x9, state
       "\x00\x00\x00\x00"   // add x9, x9, :lo12:state
       "\xe9\x03\x00\xf9"   // str x9, [sp]
       "\xaa\x0b\x40\xf9"   // ldr x10, [x29, #16]
       "\xea\x07\x00\xf9"   // str x10, [sp, #8]
       "\x00\x00\x00\x00"   // bl runtime
       "\xbf\x03\x00\x91"   // mov sp, x29
       "\xfd\x7b\xc1\xa8"   // ldp x29, x30, [sp], #16
       "\xc0\x03\x5f\xd6"); // ret
    linux_syscall(a, &runtime);
    IS(a->code.out,
       "\xe8\x03\x40\xf9"   // ldr x8, [sp]
       "\xe0\x87\x40\xa9"   // ldp x0, x1, [sp, #8]
       "\xe2\x8f\x41\xa9"   // ldp x2, x3, [sp, #24]
       "\xe4\x97\x42\xa9"   // ldp x4, x5, [sp, #40]
       "\x01\x00\x00\xd4"   // svc #0
       "\x40\x00\x00\xb4"   // cbz x0, .+8
       "\xc0\x03\x5f\xd6"   // ret
       "\xfd\x03\x1f\xaa"   // mov x29, xzr
       "\x00\x00\x00\x00"   // bl runtime
       "\x00\x00\x80\xd2"   // mov x0, #0
       "\xa8\x0b\x80\xd2"   // mov x8, #93
       "\x01\x00\x00\xd4"   // svc #0
       "\x00\x00\x20\xd4"); // brk #0
    write_text(a);
    IS(a->code.out,
       "\xfd\x7b\xbf\xa9"   // stp x29, x30, [sp, #-16]!
       "\xfd\x03\x00\x91"   // mov x29, sp
       "\xe9\x0b\x40\xf9"   // ldr x9, [sp, #16]
       "\x21\x09\x40\xa9"   // ldp x1, x2, [x9]
       "\x40\x00\x80\xd2"   // mov x0, #2
       "\x08\x08\x80\xd2"   // mov x8, #64
       "\x01\x00\x00\xd4"   // svc #0
       "\xfd\x7b\xc1\xa8"   // ldp x29, x30, [sp], #16
       "\xc0\x03\x5f\xd6"); // ret
    const Target macos = {.arch = ARCH_AARCH64, .os = OS_MACOS};
    const Link of_mac = {.checked = checked_with(a->code.out->arena, macos, &runtime)};
    a->code.link = &of_mac;
    service(a, SYSTEM_EXIT);
    IS(a->code.out,
       "\x00\x00\x00\x00"   // adrp x16, imports
       "\x00\x00\x00\x00"   // add x16, x16, :lo12:imports
       "\x10\x02\x40\xf9"   // ldr x16, [x16]
       "\x00\x02\x3f\xd6"); // blr x16
    a->code.link = NULL;
}
static void links(Arm *a) {
    static const struct {
        size_t data;
        bool is_near;
    } reached[] = {{0xffffffff, true},
                   {0x100000000, false},
                   {(size_t)0 - 0x100000000, true},
                   {(size_t)0 - 0x100000001, false}};
    for (size_t i = 0; i < sizeof reached / sizeof *reached; ++i) {
        const bool is_near = linked_at(a, reached[i].data);
        a->code.out->length = 0;
        repeat(a->code.out, 0, is_near == reached[i].is_near ? 0 : 1);
        IS(a->code.out, "");
    }
    (void)linked_at(a, (size_t)0 - 0x10000 + 8);
    IS(a->code.out,
       "\x02\x00\x00\x14"   // b .+8
       "\xff\xff\xff\x97"   // bl .-4
       "\x89\xff\xff\x90"   // adrp x9, #-0x10000
       "\x29\x21\x00\x91"   // add x9, x9, #8
       "\x1e\x00\x00\x90"   // adrp x30, #0
       "\xde\x23\x00\x91"); // add x30, x30, #8
    (void)linked_at(a, 0x12345678);
    IS(a->code.out,
       "\x02\x00\x00\x14"   // b .+8
       "\xff\xff\xff\x97"   // bl .-4
       "\x29\x1a\x09\xb0"   // adrp x9, #0x12345000
       "\x29\xe1\x19\x91"   // add x9, x9, #0x678
       "\x1e\x00\x00\x90"   // adrp x30, #0
       "\xde\x23\x00\x91"); // add x30, x30, #8
}
void hold_arm(Buffer *code, const Function *function, const Samples *samples) {
    size_t entry = 0;
    size_t slots[3] = {0};
    const Link link = {.checked = checked_with(code->arena, on_linux, NULL)};
    Arm a = {.code = {.out = code,
                      .link = &link,
                      .sites = {.moved = UNPLACED, .imports = slots},
                      .entries = &entry,
                      .function = function,
                      .message = {.arena = code->arena}}};
    immediates(&a);
    places(&a);
    stack(&a);
    operators(&a);
    built_ins(&a);
    conversions(&a);
    the_system(&a);
    panics(&a);
    instructions(&a, samples);
    starts(&a);
    links(&a);
}
