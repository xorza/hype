#pragma once
#include "sema/mir.h"

typedef struct Fixup Fixup;
struct Fixup {
    size_t at;
    const size_t *destination;
    Fixup *next;
};
typedef struct {
    Buffer *code;
    const Function *function;
    size_t *entries, *blocks;
    Fixup *fixups;
} Emitter;

void little(Buffer *out, uint64_t value, size_t bytes);
void patch(Buffer *out, size_t at, uint64_t value, size_t bytes);
bool x86_linux(const Checked *checked, const bool *reachable, Buffer *image);
bool executable(const Checked *checked, Buffer *image);
