#pragma once
#include "codegen/code.h"
#include "sema/mir/mir.h"
#include "sema/program/ty.h"
#include "source/text.h"

typedef struct {
    size_t start, end, info;
} WindowsFrame;
typedef struct {
    size_t entry_info, frame_info, thread_info;
    WindowsFrame *frames;
    size_t frame_count;
} WindowsImage;
typedef struct Fixup Fixup;
typedef struct {
    Code code;
    // On Windows alone.
    WindowsImage *windows;
    Fixup *fixups;
} X86;

#define BYTES(out, code) append((out), (Text){.data = (code), .length = sizeof(code) - 1})

void imm32(Buffer *out, uint64_t value);
size_t displacement(Buffer *out);
void set_displacement(Buffer *out, size_t at, size_t to);
void x86_normalize(Buffer *out, Type type);
void x86_load(const X86 *e, Operand value);
void x86_trap(X86 *e, const Instruction *i, unsigned condition, Trap trap);
// Ends with what is before the state, which `x86_finish` needs the place of.
bool x86_code(X86 *e);
void x86_finish(const X86 *e);
