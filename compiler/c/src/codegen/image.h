#pragma once
#include "base/arena.h"
#include "codegen/abi.h"
#include "codegen/data.h"
#include "codegen/imports.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "source/text.h"
#include "target/platform.h"

typedef struct {
    const Checked *checked;
    const bool *reachable;
    const ImageData *values;
    Imports imports;
} Link;
typedef struct {
    size_t moved, libc_start, code_base;
} LinuxStart;
// A place in the image that nothing is written at yet. Zero is a place.
#define UNPLACED SIZE_MAX
size_t *unplaced(Arena *arena, size_t count);
size_t placed(size_t at);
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
    LinuxStart start;
    const size_t *external;
    const CCall *callback;
    const Function *function, *panic_lock;
    size_t *entries, *blocks;
    Fixup *fixups;
    // Whether a conversion asks if its value fits: a check that fails clears a register, and none
    // panics.
    bool is_asked;
} Emitter;

#define NOT_MOVED "the system does not let the program write its own addresses\n"

enum { SEGMENT_ALIGN = 65536, HEAP_OFFSET = START_WORDS * 8, STATE_SIZE = HEAP_OFFSET + 8 };
const Function *language_function(const Checked *checked, Lang item);
void little(Buffer *out, uint64_t value, size_t bytes);
void patch(Buffer *out, size_t at, uint64_t value, size_t bytes);
typedef struct {
    const size_t *items;
    size_t count;
} Offsets;
Offsets relocation_offsets(Buffer *image, const Relocation *first, size_t data);
bool executable(const Checked *checked, Buffer *image);
