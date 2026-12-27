#pragma once
#include "image.h"

typedef struct ArmFix ArmFix;
typedef struct {
    Buffer *code;
    Buffer message;
    const ImageData *values;
    const Function *function;
    size_t *entries, *blocks;
    size_t data, imports, state;
    const size_t *external;
    const CCall *callback;
    const Function *panic_lock;
    Os os;
    LinuxStart start;
    ArmFix *fixes;
} Arm;

typedef enum {
    EQ = 0,
    NE = 1,
    HS = 2,
    LO = 3,
    MI = 4,
    PL = 5,
    VS = 6,
    VC = 7,
    HI = 8,
    LS = 9,
    GE = 10,
    LT = 11,
    GT = 12,
    LE = 13
} Condition;
void inst(Arm *a, uint32_t bits);
void immediate(Arm *a, unsigned reg, uint64_t bits);
void arm_load(Arm *a, unsigned reg, Operand value);
void arm_narrow(Arm *a, unsigned reg, Type type);
void arm_operand_address(Arm *a, Operand value);
void arm_trap(Arm *a, const Instruction *i, Condition condition, Trap trap);
void arm_float_in(Arm *a, unsigned bits, unsigned to, unsigned from);
void arm_float_out(Arm *a, unsigned bits);
void arm_calculate(Arm *a, const Instruction *i);
void arm_intrinsic(Arm *a, const Instruction *i);
bool arm_code(Arm *a, const Checked *checked, const bool *reachable);
bool arm_finish(const Arm *a);
