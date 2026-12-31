#pragma once
#include "codegen/image.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/text.h"

#define BYTES(out, code) append((out), (Text){.data = (code), .length = sizeof(code) - 1})

void imm32(Buffer *out, uint64_t value);
size_t displacement(Buffer *out);
void set_displacement(Buffer *out, size_t at, size_t to);
void x86_normalize(Buffer *out, Type type);
void x86_load(const Emitter *e, Operand value);
void x86_trap(Emitter *e, const Instruction *i, unsigned condition, Trap trap);
// Ends with what is before the state, which `x86_finish` needs the place of.
bool x86_code(Emitter *e, const Checked *checked, const bool *reachable);
void x86_finish(const Emitter *e);
