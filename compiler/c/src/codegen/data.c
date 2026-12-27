#include "data.h"
#include "base/bytes.h"
#include "image.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct Piece Piece;
struct Piece {
    size_t source, offset, begin, end;
    Layout layout;
    const VTable *table;
    Piece *collision, *next;
};
struct ImageData {
    const Checked *checked;
    const bool *reachable;
    Piece **buckets, *first, *last;
    size_t capacity, size, plain, delta;
    Relocation *relocations;
};

static Piece **slot(const ImageData *data, size_t source) {
    Piece **at = &data->buckets[(source / 8) % data->capacity];
    while (*at && (*at)->source != source) {
        at = &(*at)->collision;
    }
    return at;
}
static const Piece *known(const ImageData *data, size_t source) {
    const Piece *piece = *slot(data, source);
    if (!piece) {
        abort();
    }
    return piece;
}
size_t data_offset(const ImageData *data, size_t source) {
    return known(data, source)->offset;
}
static Piece *piece_at(ImageData *data, size_t source) {
    Piece **at = slot(data, source);
    if (!*at) {
        *at = NEW(data->checked->program->arena, Piece, 1);
        **at = (Piece){.source = source};
    }
    return *at;
}
static void include(ImageData *data, size_t source, Layout layout) {
    Piece *piece = piece_at(data, source);
    if (!layout.size) {
        return;
    }
    if (piece->layout.size) {
        assert(piece->layout.size == layout.size);
        return;
    }
    piece->layout = layout;
    if (data->last) {
        data->last->next = piece;
    } else {
        data->first = piece;
    }
    data->last = piece;
}
static void roots(ImageData *data, const Mir *mir) {
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind == ADDRESS && i->args[0].slot == SIZE_MAX) {
                include(data, i->data.constant, layout_of(i->args[0].type));
            }
            if (i->kind == ERASE_TYPE && i->data.table) {
                include(data, i->data.table->offset, table_layout(i->data.table->object));
            }
            const size_t count = input_count(i);
            for (size_t j = 0; j < count; j++) {
                const Operand arg = i->args[j];
                if (arg.kind == TEXT_OPERAND) {
                    include(data, (size_t)arg.value, layout_of(arg.type));
                }
            }
        }
    }
}
static int by_offset(const void *left, const void *right) {
    const Relocation *a = left, *b = right;
    return (a->offset > b->offset) - (a->offset < b->offset);
}
static size_t first_link(const Relocation *links, size_t count, size_t start) {
    size_t low = 0, high = count;
    while (low < high) {
        const size_t middle = low + (high - low) / 2;
        if (links[middle].offset < start) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    return low;
}
static size_t super_address(const ImageData *data, const Piece *piece, size_t field) {
    const unsigned char *bytes = (const unsigned char *)data->checked->constants.data;
    return piece->source + (size_t)read_bits(bytes + piece->source + field, 8);
}
static void include_supers(ImageData *data, const Piece *piece) {
    for (size_t field = piece->table->count * 8; field < piece->layout.size; field += 8) {
        const size_t source = super_address(data, piece, field);
        const VTable *table = known(data, source)->table;
        include(data, source, table_layout(table->object));
    }
}
static void place(ImageData *data, Piece *piece) {
    piece->offset = align_up(data->size, piece->layout.alignment);
    data->size = piece->offset + piece->layout.size;
}
static void locate(ImageData *data, Relocation *links) {
    for (Piece *p = data->first; p; p = p->next) {
        if (p->begin != p->end) {
            place(data, p);
        }
    }
    data->plain = data->size;
    for (Piece *p = data->first; p; p = p->next) {
        if (p->begin == p->end) {
            place(data, p);
        }
    }
    Relocation **tail = &data->relocations;
    for (const Piece *p = data->first; p; p = p->next) {
        for (size_t i = p->begin; i < p->end; i++) {
            Relocation *r = &links[i];
            r->offset = p->offset + (r->offset - p->source);
            r->target = data_offset(data, r->target - r->addend) + r->addend;
            *tail = r;
            tail = &r->next;
        }
    }
    *tail = NULL;
}
size_t code_delta(const ImageData *data) {
    return data->delta;
}
size_t plain_offset(const ImageData *data) {
    return data->plain;
}
const ImageData *link_data(const Checked *checked, const bool *reachable, size_t delta) {
    Arena *arena = checked->program->arena;
    size_t count = 0;
    for (const Relocation *r = checked->relocations; r; r = r->next) {
        count++;
    }
    Relocation *links = NEW(arena, Relocation, count);
    size_t index = 0;
    for (const Relocation *r = checked->relocations; r; r = r->next) {
        links[index++] = *r;
    }
    if (count) {
        qsort(links, count, sizeof(*links), by_offset);
    }
    ImageData *data = NEW(arena, ImageData, 1);
    *data = (ImageData){.checked = checked,
                        .reachable = reachable,
                        .delta = delta,
                        .capacity = 1 + checked->count + count};
    data->buckets = (Piece **)NEW(arena, Piece *, data->capacity);
    memset((void *)data->buckets, 0, data->capacity * sizeof(*data->buckets));
    for (const VTable *t = checked->tables; t; t = t->next) {
        piece_at(data, t->offset)->table = t;
    }
    for (const Function *f = checked->functions; f; f = f->next) {
        if (f->mir && reachable[f->index]) {
            roots(data, f->mir);
        }
    }
    // A retained object can refer to another object, including a slice of one already seen.
    for (Piece *p = data->first; p; p = p->next) {
        if (p->table) {
            include_supers(data, p);
            continue;
        }
        p->begin = first_link(links, count, p->source);
        p->end = p->begin;
        while (p->end < count && links[p->end].offset < p->source + p->layout.size) {
            const Relocation *r = &links[p->end++];
            include(data, r->target - r->addend, r->layout);
        }
    }
    locate(data, links);
    return data;
}
const Relocation *data_relocations(const ImageData *data) {
    return data->relocations;
}
size_t emit_data(const ImageData *data, Buffer *image, uint64_t base) {
    const size_t start = align_up(image->length, 8);
    repeat(image, 0, start - image->length + data->size);
    const Buffer *pool = &data->checked->constants;
    for (const Piece *p = data->first; p; p = p->next) {
        assert(p->source + p->layout.size <= pool->length);
        memcpy(image->data + start + p->offset, pool->data + p->source, p->layout.size);
    }
    for (const Relocation *r = data->relocations; r; r = r->next) {
        patch(image, start + r->offset, base + start + r->target, 8);
    }
    return start;
}
void patch_tables(Buffer *image, const ImageData *data, size_t start, const size_t *entries) {
    const size_t first = first_method(data->checked);
    for (const VTable *table = data->checked->tables; table; table = table->next) {
        const Piece *p = known(data, table->offset);
        if (!p->layout.size) {
            continue;
        }
        const size_t base = start + p->offset;
        for (size_t k = first; k < table->count; k++) {
            const Function *f = table->methods[k];
            if (f && f->index < data->checked->count && data->reachable[f->index]) {
                patch(image, base + k * 8, entries[f->index] + data->delta - base, 8);
            }
        }
        for (size_t field = table->count * 8; field < p->layout.size; field += 8) {
            const size_t source = super_address(data, p, field);
            patch(image, base + field, data_offset(data, source) - p->offset, 8);
        }
    }
}
