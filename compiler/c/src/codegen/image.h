#pragma once
#include "data.h"

typedef struct {
    const char **names;
    size_t count;
    size_t *by_index;
} Imports;
Imports system_imports(const Checked *checked, const bool *reachable, const char *const *builtins,
                       size_t count);
static inline bool external_function(const Function *f) {
    return !f->mir && f->intrinsic == NO_INTRINSIC;
}
typedef struct {
    size_t start, end, info;
} WindowsFrame;
typedef struct {
    size_t entry_info, frame_info, thread_info;
    WindowsFrame *frames;
    size_t frame_count;
    size_t exit_process, std_handle, write_file;
    const size_t *external;
} WindowsImage;
typedef struct Fixup Fixup;
struct Fixup {
    size_t at;
    const size_t *destination;
    Fixup *next;
};
typedef struct {
    Buffer *code;
    Buffer message;
    const ImageData *values;
    size_t data, state;
    WindowsImage *windows;
    const Function *function, *panic_lock;
    size_t *entries, *blocks;
    Fixup *fixups;
} Emitter;

enum { SEGMENT_ALIGN = 65536, HEAP_OFFSET = START_WORDS * 8, STATE_SIZE = HEAP_OFFSET + 8 };
const Function *language_function(const Checked *checked, Lang item);
const Function *runtime_function(const Checked *checked, Intrinsic op);
void little(Buffer *out, uint64_t value, size_t bytes);
void patch(Buffer *out, size_t at, uint64_t value, size_t bytes);
bool x86_code(Emitter *e, const Checked *checked, const bool *reachable);
typedef struct {
    const size_t *items;
    size_t count;
} Offsets;
Offsets relocation_offsets(Buffer *image, const Relocation *first, size_t data);
bool elf_executable(const Checked *checked, const bool *reachable, const ImageData *values,
                    Buffer *image);
bool macho_executable(const Checked *checked, const bool *reachable, const ImageData *values,
                      Buffer *image);
bool pe_executable(const Checked *checked, const bool *reachable, const ImageData *values,
                   Buffer *image);
bool executable(const Checked *checked, Buffer *image);
