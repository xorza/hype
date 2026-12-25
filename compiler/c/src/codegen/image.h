#pragma once
#include "sema/mir.h"

typedef struct {
    size_t exit_process, std_handle, write_file;
} WindowsImports;
typedef struct Fixup Fixup;
struct Fixup {
    size_t at;
    const size_t *destination;
    Fixup *next;
};
typedef struct {
    Buffer *code;
    size_t data, state;
    const WindowsImports *windows;
    const Function *function, *panic_lock;
    size_t *entries, *blocks;
    Fixup *fixups;
} Emitter;

enum {
    ELF_BASE = 0x400000,
    SEGMENT_ALIGN = 65536,
    HEAP_OFFSET = START_WORDS * 8,
    STATE_SIZE = HEAP_OFFSET + 8
};
const Function *language_function(const Checked *checked, Lang item);
const Function *runtime_function(const Checked *checked, Intrinsic op);
void little(Buffer *out, uint64_t value, size_t bytes);
void patch(Buffer *out, size_t at, uint64_t value, size_t bytes);
void patch_tables(Buffer *image, const Checked *checked, size_t data, const size_t *entries,
                  const bool *reachable);
bool x86_code(Emitter *e, const Checked *checked, const bool *reachable);
typedef struct {
    const size_t *items;
    size_t count;
} Offsets;
Offsets relocation_offsets(Buffer *image, const Relocation *first, size_t data);
size_t emit_data(const Checked *checked, Buffer *image, uint64_t base);
bool macho_executable(const Checked *checked, const bool *reachable, Buffer *image);
bool pe_executable(const Checked *checked, const bool *reachable, Buffer *image);
bool executable(const Checked *checked, Buffer *image);
