#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "source/text.h"

typedef enum {
    NO_FAULT,
    PAST_END,
    EXPIRED,
    READ_ONLY_DATA,
    NOT_SET,
    MISALIGNED,
    NO_POINTER,
    POINTER_AS_NUMBER,
    BAD_VALUE,
    FREE_MISMATCH,
    APART,
    OVERLAPPING,
    RELOCKED,
    NOT_LOCKED,
    ADDRESS_LIMIT
} Undefined;

typedef struct {
    unsigned char *bytes, *marks;
} Cells;
typedef struct {
    uint64_t bits;
    bool address;
} Word;
typedef struct Allocation Allocation;
typedef struct KeptBlock KeptBlock;
typedef struct {
    Cells cells;
    Layout layout;
    size_t offset, data_start;
    KeptBlock **saved;
    DataSource source;
} StoredBlock;
typedef struct {
    Arena *arena;
    Undefined fault;
    Cells root, constants;
    size_t constant_capacity, constant_length, heap_bytes;
    // The bytes written that no step was taken for yet.
    uint64_t work;
    // The blocks of a run by their identity, which counts up from 1, and how many there are.
    Allocation **buckets, *available, *heap_free[31];
    size_t live;
    uint32_t identity;
    // The parts of the program's data that are borrowed, by their identity, which counts down from
    // the greatest, and by where they start. The data only grows, so they are there for every run,
    // as what is laid out of it is: up to `constant_length`, and the references from `laid` on.
    Allocation **data, **data_at;
    size_t data_count, data_room;
    const Relocation *laid;
    Word start;
} Storage;

// How much memory a run may hold, and what each allocation counts for beside its own bytes.
enum { HEAP_BYTES_MAX = 1024 * 1024 * 1024, HEADER_SIZE = 16 };

typedef enum { OBSERVE, MODIFY } AccessMode;
static inline void storage_error(Storage *s, Undefined why) {
    if (!s->fault) {
        s->fault = why;
    }
}
const char *undefined_message(Undefined why);
void reset_storage(Storage *s, const Checked *checked);
Cells new_cells(Arena *arena, size_t count);
Cells cells_at(Cells cells, size_t offset);
void unset_cells(Storage *s, Cells dest, size_t width);
void transfer(Storage *s, Cells dest, Cells from, size_t width);
void put_number(Cells dest, size_t width, uint64_t bits);
void put_word(Cells dest, Word word);
void put_bytes(Cells dest, Text bytes);
Text terminated_text(Storage *s, Word at, size_t unit);
uint64_t get_number(Storage *s, Cells from, size_t width);
Word get_word(Storage *s, Cells from);
bool check_bytes(Storage *s, Cells from, size_t width);
Word borrow_local(Storage *s, Allocation **locals, size_t slot, Cells from, Layout layout);
void end_local(Storage *s, Allocation **locals, size_t slot);
void end_frame(Storage *s, Allocation *locals);
Word borrow_data(Storage *s, size_t offset, Layout layout, DataSource source);
Cells access_memory(Storage *s, Word address, Layout layout, AccessMode mode);
Word allocate_heap(Storage *s, Layout layout);
void release_heap(Storage *s, Word address, Layout layout);
void copy_memory(Storage *s, Word from, Word to, size_t size);
Word move_pointer(Storage *s, Word at, size_t stride, uint64_t count, Intrinsic direction);
uint64_t pointer_distance(Storage *s, Word a, Word b, size_t stride);
StoredBlock stored_block(Storage *s, Word at);
