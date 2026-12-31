#pragma once
#include "codegen/abi.h"
#include "codegen/data.h"
#include "codegen/image.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include "target/platform.h"

typedef struct ArmFix ArmFix;
typedef struct {
    Buffer *code;
    Buffer message;
    const ImageData *values;
    const Function *function;
    size_t *entries, *blocks;
    const Imports *imports;
    Sites sites;
    const CCall *callback;
    const Function *panic_lock;
    // Whether a conversion asks if its value fits: a check that fails clears a register, and none
    // panics.
    bool is_asked;
    Os os;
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
// Ends with what is before the state on Linux, and before the imports, the data and the state on
// macOS, whose places `arm_finish` needs.
bool arm_code(Arm *a, const Checked *checked, const bool *reachable);
bool arm_finish(const Arm *a);
