#include "constants.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/value/integer.h"
#include "source/text.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static size_t store_constant(Buffer *pool, Type type) {
    const Layout layout = layout_of(type);
    const size_t start = align_up(pool->length, layout.alignment);
    repeat(pool, 0, start - pool->length + layout.size);
    return start;
}
Relocation *relocate(Checked *checked, size_t offset, size_t target, DataSource source,
                     Layout layout) {
    Relocation *r = NEW(checked->constants.arena, Relocation, 1);
    *r = (Relocation){.offset = offset,
                      .target = target,
                      .source = source,
                      .layout = layout,
                      .next = checked->relocations};
    checked->relocations = r;
    return r;
}
static int by_offset(const void *left, const void *right) {
    const Relocation *a = left, *b = right;
    return (a->offset > b->offset) - (a->offset < b->offset);
}
Links sort_links(const Checked *checked) {
    size_t count = 0;
    for (const Relocation *r = checked->relocations; r; r = r->next) {
        count++;
    }
    const Links links = {.items = NEW(checked->program->arena, Relocation, count), .count = count};
    size_t index = 0;
    for (const Relocation *r = checked->relocations; r; r = r->next) {
        links.items[index++] = *r;
    }
    if (count) {
        qsort(links.items, count, sizeof(*links.items), by_offset);
    }
    return links;
}
size_t first_link(Links links, size_t offset) {
    size_t low = 0, high = links.count;
    while (low < high) {
        const size_t middle = low + (high - low) / 2;
        if (links.items[middle].offset < offset) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    return low;
}
bool promotable(const Expr *e) {
    if (layout_of(e->type).state == TOO_LARGE) {
        return false;
    }
    if (e->kind == CLOSURE) {
        if (e->first || !is_closure(e->type) || named_record(e->type)->closure->waits) {
            return false;
        }
        const Function *root = named_record(e->type)->closure->enclosing;
        return root->origin || root->generics.count == root->effects.direct;
    }
    if (e->kind == GLOBAL) {
        return e->named->value != NULL;
    }
    if (e->kind == LITERAL) {
        return true;
    }
    if (e->kind == BORROW) {
        return e->type.kind == SHARED_REF && copyable(e->first->type) && promotable(e->first);
    }
    if (e->kind == UNSIZE) {
        return e->first->kind == BORROW && promotable(e->first);
    }
    if (e->kind != ARRAY && e->kind != TUPLE && e->kind != STRUCT && e->kind != VARIANT) {
        return false;
    }
    for (const Expr *child = e->first; child; child = child->next) {
        if (!promotable(child)) {
            return false;
        }
    }
    return true;
}

static void store(Checked *checked, const Expr *e, size_t offset) {
    Buffer *pool = &checked->constants;
    if (e->kind == GLOBAL) {
        const size_t start = e->named->offset;
        const size_t size = layout_of(e->type).size;
        if (size) {
            memcpy(pool->data + offset, pool->data + start, size);
        }
        const Relocation *r = e->named->references;
        for (size_t i = 0; i < e->named->reference_count; i++, r = r->next) {
            assert(r->offset - start < size);
            Relocation *copy =
                relocate(checked, offset + (r->offset - start), r->target, r->source, r->layout);
            copy->addend = r->addend;
        }
    } else if (e->kind == BORROW || e->kind == UNSIZE) {
        const Expr *value = e->kind == UNSIZE ? e->first->first : e->first;
        const size_t target = promote(checked, value);
        relocate(checked, offset, target, (DataSource){.kind = GLOBAL_BYTES, .expr = value},
                 layout_of(value->type));
        if (e->kind == UNSIZE) {
            write_bits((unsigned char *)pool->data + offset + 8, 8, array_length(value->type));
        }
    } else if (e->kind != LITERAL) {
        if (e->kind == VARIANT) {
            const Record *r = record_of(e->type);
            uint64_t tag = 0;
            if (tag_bits(r, e->value.variant->index, &tag)) {
                write_bits((unsigned char *)pool->data + offset + r->tag.offset, r->tag.width, tag);
            }
        }
        size_t index = field_start(e);
        for (const Expr *child = e->first; child; child = child->next) {
            const size_t field = child->label ? child->label->index : index++;
            store(checked, child, offset + field_offset(e->type, field));
        }
    } else if (reference(e->type)) {
        const Text text = e->value.text;
        relocate(checked, offset, pool->length, (DataSource){.kind = TEXT_BYTES, .expr = e},
                 laid_out(text.length, 1));
        write_bits((unsigned char *)pool->data + offset + 8, 8, text.length);
        append(pool, text);
    } else {
        const size_t bytes = layout_of(e->type).size;
        if (bytes) {
            write_bits((unsigned char *)pool->data + offset, bytes,
                       stored_bits(e->type, e->value.bits));
        }
    }
}
size_t promote(Checked *checked, const Expr *e) {
    if (e->kind == GLOBAL) {
        return e->named->offset;
    }
    const size_t start = store_constant(&checked->constants, e->type);
    store(checked, e, start);
    return start;
}
Operand literal_operand(Checked *checked, const Expr *e) {
    if (reference(e->type)) {
        return (Operand){.type = e->type,
                         .slot = SIZE_MAX,
                         .value = promote(checked, e),
                         .kind = TEXT_OPERAND,
                         .source.text = &e->value.text};
    }
    return number_operand(e->type, e->value.bits);
}
