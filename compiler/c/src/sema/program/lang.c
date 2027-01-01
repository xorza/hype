#include "lang.h"
#include "syntax/node.h"
#include "target/platform.h"

static const Operator operators[V_SHR_ASSIGN + 1] = {
    [V_ADD] = {.lang = LI_ADD, .name = "add"},
    [V_SUB] = {.lang = LI_SUB, .name = "sub"},
    [V_MUL] = {.lang = LI_MUL, .name = "mul"},
    [V_DIV] = {.lang = LI_DIV, .name = "div"},
    [V_REM] = {.lang = LI_REM, .name = "rem"},
    [V_NEG] = {.lang = LI_NEG, .name = "neg"},
    [V_BIT_AND] = {.lang = LI_BIT_AND, .name = "bit_and"},
    [V_BIT_OR] = {.lang = LI_BIT_OR, .name = "bit_or"},
    [V_BIT_XOR] = {.lang = LI_BIT_XOR, .name = "bit_xor"},
    [V_SHL] = {.lang = LI_SHL, .name = "shl"},
    [V_SHR] = {.lang = LI_SHR, .name = "shr"},
    [V_NOT] = {.lang = LI_NOT, .name = "not"},
    [V_BIT_AND_ASSIGN] = {.lang = LI_BIT_AND_ASSIGN, .name = "bit_and_assign"},
    [V_BIT_OR_ASSIGN] = {.lang = LI_BIT_OR_ASSIGN, .name = "bit_or_assign"},
    [V_BIT_XOR_ASSIGN] = {.lang = LI_BIT_XOR_ASSIGN, .name = "bit_xor_assign"},
    [V_SHL_ASSIGN] = {.lang = LI_SHL_ASSIGN, .name = "shl_assign"},
    [V_SHR_ASSIGN] = {.lang = LI_SHR_ASSIGN, .name = "shr_assign"},
    [V_ADD_ASSIGN] = {.lang = LI_ADD_ASSIGN, .name = "add_assign"},
    [V_SUB_ASSIGN] = {.lang = LI_SUB_ASSIGN, .name = "sub_assign"},
    [V_MUL_ASSIGN] = {.lang = LI_MUL_ASSIGN, .name = "mul_assign"},
    [V_DIV_ASSIGN] = {.lang = LI_DIV_ASSIGN, .name = "div_assign"},
    [V_REM_ASSIGN] = {.lang = LI_REM_ASSIGN, .name = "rem_assign"},
    [V_EQ] = {.lang = LI_EQ, .name = "eq"},
    [V_NE] = {.lang = LI_EQ, .name = "ne"},
    [V_LT] = {.lang = LI_ORD, .name = "lt"},
    [V_GT] = {.lang = LI_ORD, .name = "gt"},
    [V_LE] = {.lang = LI_ORD, .name = "le"},
    [V_GE] = {.lang = LI_ORD, .name = "ge"}};

Operator operator_of(Tag op) {
    return operators[op];
}

static const Operator gpu_operators[V_SHR_ASSIGN + 1] = {
    [V_ADD] = {.lang = LI_GPU_ADD, .name = "add"},
    [V_SUB] = {.lang = LI_GPU_SUB, .name = "sub"},
    [V_MUL] = {.lang = LI_GPU_MUL, .name = "mul"},
    [V_DIV] = {.lang = LI_GPU_DIV, .name = "div"},
    [V_NEG] = {.lang = LI_GPU_NEG, .name = "neg"},
    [V_ADD_ASSIGN] = {.lang = LI_GPU_ADD_ASSIGN, .name = "add_assign"},
    [V_SUB_ASSIGN] = {.lang = LI_GPU_SUB_ASSIGN, .name = "sub_assign"},
    [V_MUL_ASSIGN] = {.lang = LI_GPU_MUL_ASSIGN, .name = "mul_assign"},
    [V_DIV_ASSIGN] = {.lang = LI_GPU_DIV_ASSIGN, .name = "div_assign"},
};

Operator gpu_operator_of(Tag op) {
    return gpu_operators[op];
}

const char *os_variant(Os os) {
    static const char *const names[] = {
        [OS_LINUX] = "Linux", [OS_MACOS] = "Macos", [OS_WINDOWS] = "Windows"};
    return names[os];
}

const char *arch_variant(Arch arch) {
    static const char *const names[] = {[ARCH_AARCH64] = "Aarch64", [ARCH_X86_64] = "X86_64"};
    return names[arch];
}
