#include "storage.h"
#include "base/bytes.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

// A pointer carries a fresh allocation identity above the offset. Its bytes retain their
// positions in the word, so a partial copy cannot turn the bits of a number into a pointer.
enum {
    BUCKETS = 16384,
    HEAP_LIMIT = 1024 * 1024 * 1024,
    HEADER_SIZE = 16,
    MAX_ALIGNMENT = 4096,
    UNSET_MARK = 0,
    NUMBER_MARK = 1,
    POINTER_MARK = 2
};
struct Allocation {
    enum { STACK_STORAGE, HEAP_STORAGE, DATA_STORAGE } kind;
    Layout layout;
    Cells cells;
    size_t slot;
    uint32_t id;
    KeptBlock *saved;
    DataSource source;
    Allocation *next, *local;
};

const char *undefined_message(Undefined why) {
    static const char *const messages[] = {
        [PAST_END] = "a value is read or written past its end, or a pointer moved past it",
        [EXPIRED] = "a reference or a pointer is used after what it refers to ended",
        [READ_ONLY_DATA] = "the program's data, which never changes, is written to",
        [NOT_SET] = "a byte that was never written is read",
        [MISALIGNED] = "a value is read or written where its alignment is not",
        [NO_POINTER] = "bytes that hold no pointer are used as one",
        [POINTER_AS_NUMBER] = "the bytes of a pointer are read as a number",
        [BAD_VALUE] = "a value is read that its type does not have",
        [FREE_MISMATCH] =
            ("memory is freed that the heap did not give, or with another size or alignment than "
             "it was asked"),
        [APART] = ("the distance of two pointers is asked that do not point into one value a whole "
                   "number of values apart"),
        [OVERLAPPING] = "bytes are copied to a place that shares some with where they are",
        [RELOCKED] = "a lock is taken again inside itself, which would wait for ever",
        [NOT_LOCKED] = "a lock is given up that is not held",
        [ADDRESS_LIMIT] = "the interpreter ran out of allocation identities",
    };
    if (why == NO_FAULT || (size_t)why >= sizeof(messages) / sizeof(*messages)) {
        abort();
    }
    return messages[why];
}
Cells new_cells(Arena *arena, size_t count) {
    unsigned char *data = arena_take(arena, count, 2);
    return (Cells){data, data + count};
}
Cells cells_at(Cells cells, size_t offset) {
    if (!cells.bytes) {
        return cells;
    }
    return (Cells){cells.bytes + offset, cells.marks + offset};
}
void unset_cells(Storage *s, Cells dest, size_t width) {
    s->work += width;
    memset(dest.bytes, 0, width);
    memset(dest.marks, UNSET_MARK, width);
}
void transfer(Storage *s, Cells dest, Cells from, size_t width) {
    s->work += width;
    assert(dest.bytes);
    assert(from.bytes);
    memmove(dest.bytes, from.bytes, width);
    memmove(dest.marks, from.marks, width);
}
void put_number(Cells dest, size_t width, uint64_t bits) {
    write_bits(dest.bytes, width, bits);
    memset(dest.marks, NUMBER_MARK, width);
}
void put_bytes(Cells dest, Text bytes) {
    if (bytes.length) {
        memcpy(dest.bytes, bytes.data, bytes.length);
        memset(dest.marks, NUMBER_MARK, bytes.length);
    }
}
void put_word(Cells dest, Word word) {
    write_bits(dest.bytes, 8, word.bits);
    if (word.address) {
        for (unsigned i = 0; i < 8; i++) {
            dest.marks[i] = (unsigned char)(POINTER_MARK + i);
        }
    } else {
        memset(dest.marks, NUMBER_MARK, 8);
    }
}
bool check_bytes(Storage *s, Cells from, size_t width) {
    if (s->fault) {
        return false;
    }
    for (size_t i = 0; i < width; i++) {
        if (from.marks[i] != NUMBER_MARK) {
            storage_error(s, from.marks[i] == UNSET_MARK ? NOT_SET : POINTER_AS_NUMBER);
            return false;
        }
    }
    return true;
}
uint64_t get_number(Storage *s, Cells from, size_t width) {
    return check_bytes(s, from, width) ? read_bits(from.bytes, width) : 0;
}
Word get_word(Storage *s, Cells from) {
    if (s->fault) {
        return (Word){0};
    }
    const bool pointer_mark = from.marks[0] == POINTER_MARK;
    for (unsigned i = 0; i < 8; i++) {
        if (from.marks[i] != (pointer_mark ? POINTER_MARK + i : NUMBER_MARK)) {
            storage_error(s, from.marks[i] == UNSET_MARK ? NOT_SET : NO_POINTER);
            return (Word){0};
        }
    }
    return (Word){read_bits(from.bytes, 8), pointer_mark};
}

static uint32_t identity(Word at) {
    return (uint32_t)(at.bits >> 32U);
}
static Word beginning(const Allocation *block) {
    return (Word){(uint64_t)block->id << 32U, true};
}
static Allocation *find_block(const Storage *s, Word at) {
    if (at.address) {
        const uint32_t id = identity(at);
        for (Allocation *a = s->buckets[id % BUCKETS]; a; a = a->next) {
            if (a->id == id) {
                return a;
            }
        }
    }
    return NULL;
}
static Allocation *block_at(Storage *s, Word at) {
    Allocation *block = find_block(s, at);
    if (!block) {
        storage_error(s, at.address ? EXPIRED : NO_POINTER);
    }
    return block;
}
static Allocation *take_block(Storage *s, Allocation **list) {
    Allocation *block = *list;
    if (block) {
        *list = block->next;
    } else {
        block = NEW(s->arena, Allocation, 1);
        *block = (Allocation){0};
    }
    if (s->identity == UINT32_MAX) {
        storage_error(s, ADDRESS_LIMIT);
        return NULL;
    }
    block->id = ++s->identity;
    block->saved = NULL;
    Allocation **bucket = &s->buckets[block->id % BUCKETS];
    block->next = *bucket;
    *bucket = block;
    return block;
}
static Allocation **heap_pool(Storage *s, size_t bytes) {
    size_t i = 0;
    while (((size_t)1 << i) < bytes) {
        ++i;
    }
    return &s->heap_free[i];
}
static void recycle(Storage *s, Allocation *a) {
    Allocation **list = a->kind == HEAP_STORAGE ? heap_pool(s, a->layout.size) : &s->available;
    a->next = *list;
    *list = a;
}
static void forget_block(Storage *s, Allocation *block) {
    Allocation **bucket = &s->buckets[block->id % BUCKETS];
    while (*bucket != block) {
        bucket = &(*bucket)->next;
    }
    *bucket = block->next;
    recycle(s, block);
}
Word borrow_local(Storage *s, Allocation **locals, size_t slot, Cells from, Layout layout) {
    for (Allocation *a = *locals; a; a = a->local) {
        if (a->slot == slot) {
            return beginning(a);
        }
    }
    Allocation *a = take_block(s, &s->available);
    if (!a) {
        return (Word){0};
    }
    a->kind = STACK_STORAGE;
    a->layout = layout;
    a->cells = from;
    a->slot = slot;
    a->local = *locals;
    *locals = a;
    return beginning(a);
}
void end_local(Storage *s, Allocation **locals, size_t slot) {
    while (*locals) {
        Allocation *a = *locals;
        if (a->slot == slot) {
            *locals = a->local;
            forget_block(s, a);
            return;
        }
        locals = &a->local;
    }
}
void end_frame(Storage *s, Allocation *locals) {
    while (locals) {
        Allocation *next = locals->local;
        forget_block(s, locals);
        locals = next;
    }
}
Word borrow_data(Storage *s, size_t offset, Layout layout, DataSource source) {
    if (offset > s->constant_length || layout.size > s->constant_length - offset) {
        storage_error(s, PAST_END);
        return (Word){0};
    }
    Allocation **list = &s->literals[(offset >> 2U) % BUCKETS];
    for (Allocation *a = *list; a; a = a->local) {
        if (a->slot == offset && a->layout.size == layout.size &&
            a->layout.alignment == layout.alignment) {
            return beginning(a);
        }
    }
    Allocation *a = take_block(s, &s->available);
    if (!a) {
        return (Word){0};
    }
    a->kind = DATA_STORAGE;
    a->source = source;
    a->layout = layout;
    a->cells = cells_at(s->constants, offset);
    a->slot = offset;
    a->local = *list;
    *list = a;
    return beginning(a);
}
Word allocate_heap(Storage *s, Layout layout) {
    if (!layout.alignment || layout.alignment > MAX_ALIGNMENT ||
        (layout.alignment & (layout.alignment - 1)) || layout.size > HEAP_LIMIT - HEADER_SIZE ||
        s->heap_bytes > HEAP_LIMIT - HEADER_SIZE - layout.size) {
        return (Word){0};
    }
    Allocation **list = heap_pool(s, layout.size);
    Allocation *a = take_block(s, list);
    if (!a) {
        return (Word){0};
    }
    a->kind = HEAP_STORAGE;
    a->layout = layout;
    if (!a->cells.bytes) {
        a->cells = new_cells(s->arena, (size_t)1 << (size_t)(list - s->heap_free));
    }
    s->heap_bytes += layout.size + HEADER_SIZE;
    unset_cells(s, a->cells, layout.size);
    return beginning(a);
}
void release_heap(Storage *s, Word address, Layout layout) {
    Allocation *a = address.address ? block_at(s, address) : NULL;
    if (!a || a->kind != HEAP_STORAGE || (uint32_t)address.bits != 0 ||
        a->layout.size != layout.size || a->layout.alignment != layout.alignment) {
        storage_error(s, FREE_MISMATCH);
        return;
    }
    s->heap_bytes -= a->layout.size + HEADER_SIZE;
    forget_block(s, a);
}
Cells access_memory(Storage *s, Word address, Layout layout, AccessMode mode) {
    if (s->fault) {
        return (Cells){0};
    }
    if (!address.address && !layout.size) {
        return s->constants;
    }
    const Allocation *a = block_at(s, address);
    if (!a) {
        return (Cells){0};
    }
    const size_t offset = (uint32_t)address.bits;
    if (offset > a->layout.size || layout.size > a->layout.size - offset) {
        storage_error(s, PAST_END);
        return (Cells){0};
    }
    if (layout.alignment > 1 &&
        (layout.alignment > a->layout.alignment || offset % layout.alignment)) {
        storage_error(s, MISALIGNED);
        return (Cells){0};
    }
    if (layout.size && mode == MODIFY && a->kind == DATA_STORAGE) {
        storage_error(s, READ_ONLY_DATA);
        return (Cells){0};
    }
    return cells_at(a->cells, offset);
}
Text terminated_text(Storage *s, Word at, size_t unit) {
    assert(unit == 1 || unit == 2);
    const Allocation *a = block_at(s, at);
    if (!a) {
        return (Text){0};
    }
    const size_t start = (uint32_t)at.bits;
    for (size_t offset = start; offset + unit <= a->layout.size; offset += unit) {
        if (!get_number(s, cells_at(a->cells, offset), unit)) {
            if (s->fault) {
                return (Text){0};
            }
            return (Text){(const char *)a->cells.bytes + start, offset - start};
        }
    }
    storage_error(s, PAST_END);
    return (Text){0};
}
StoredBlock stored_block(Storage *s, Word at) {
    Allocation *a = block_at(s, at);
    if (!a || a->kind == STACK_STORAGE) {
        storage_error(s, EXPIRED);
        return (StoredBlock){0};
    }
    return (StoredBlock){
        a->cells,          a->layout,
        (uint32_t)at.bits, a->kind == DATA_STORAGE ? a->slot : SIZE_MAX,
        &a->saved,         a->kind == DATA_STORAGE ? a->source : (DataSource){.kind = HEAP_BYTES}};
}
void copy_memory(Storage *s, Word from, Word to, size_t size) {
    if (size && from.address && to.address && identity(from) == identity(to) &&
        (from.bits < to.bits ? to.bits - from.bits : from.bits - to.bits) < size) {
        storage_error(s, OVERLAPPING);
        return;
    }
    const Layout layout = laid_out(size, 1);
    const Cells input = access_memory(s, from, layout, OBSERVE);
    const Cells output = access_memory(s, to, layout, MODIFY);
    if (input.bytes && output.bytes) {
        transfer(s, output, input, size);
    }
}
Word move_pointer(Storage *s, Word at, size_t stride, uint64_t count, Intrinsic direction) {
    if (!stride || !count) {
        return at;
    }
    const Allocation *a = block_at(s, at);
    if (!a) {
        return (Word){0};
    }
    const size_t offset = (uint32_t)at.bits;
    if (offset > a->layout.size ||
        count > (direction == PTR_ADD ? a->layout.size - offset : offset) / stride) {
        storage_error(s, PAST_END);
        return (Word){0};
    }
    const uint64_t bytes = count * stride;
    at.bits = direction == PTR_ADD ? at.bits + bytes : at.bits - bytes;
    return at;
}
uint64_t pointer_distance(Storage *s, Word a, Word b, size_t stride) {
    (void)access_memory(s, a, laid_out(0, 1), OBSERVE);
    (void)access_memory(s, b, laid_out(0, 1), OBSERVE);
    const uint64_t distance = a.bits >= b.bits ? a.bits - b.bits : b.bits - a.bits;
    if (!stride || a.address != b.address ||
        (a.address ? identity(a) != identity(b) : a.bits != b.bits) || distance % stride) {
        storage_error(s, APART);
        return 0;
    }
    return a.bits >= b.bits ? distance / stride : 0 - distance / stride;
}
void reset_storage(Storage *s, const Checked *checked) {
    s->fault = NO_FAULT;
    if (!s->arena) {
        s->arena = checked->program->arena;
        s->buckets = (Allocation **)NEW(s->arena, Allocation *, BUCKETS);
        s->literals = (Allocation **)NEW(s->arena, Allocation *, BUCKETS);
        memset((void *)s->buckets, 0, BUCKETS * sizeof(*s->buckets));
    } else {
        for (size_t i = 0; i < BUCKETS; i++) {
            Allocation *a = s->buckets[i];
            while (a) {
                Allocation *next = a->next;
                recycle(s, a);
                a = next;
            }
            s->buckets[i] = NULL;
        }
    }
    s->identity = 0;
    s->heap_bytes = 0;
    s->work = 0;
    memset((void *)s->literals, 0, BUCKETS * sizeof(*s->literals));
    s->constant_length = checked->constants.length;
    if (s->constant_length > UINT32_MAX) {
        storage_error(s, ADDRESS_LIMIT);
        return;
    }
    if (s->constant_capacity <= s->constant_length) {
        s->constant_capacity = align_up(s->constant_length + 1, 65536);
        s->constants = new_cells(s->arena, s->constant_capacity);
    }
    if (s->constant_length) {
        memcpy(s->constants.bytes, checked->constants.data, s->constant_length);
        memset(s->constants.marks, NUMBER_MARK, s->constant_length);
    }
    for (const Relocation *r = checked->relocations; r; r = r->next) {
        Word p = borrow_data(s, r->target - r->addend, r->layout, r->source);
        if (s->fault) {
            return;
        }
        p.bits += r->addend;
        put_word(cells_at(s->constants, r->offset), p);
    }
}
