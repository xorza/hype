#pragma once
#include "base/arena.h"
#include "codegen/data.h"
#include "codegen/imports.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "source/text.h"

typedef struct {
    const Checked *checked;
    const bool *reachable;
    const ImageData *values;
    Imports imports;
} Link;
// A place in the image that nothing is written at yet. Zero is a place.
#define UNPLACED SIZE_MAX
size_t *unplaced(Arena *arena, size_t count);
size_t placed(size_t at);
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
