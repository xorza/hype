#include "constants.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/machine/interpret.h"
#include "sema/machine/operands.h"
#include "sema/machine/storage.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/token.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static size_t store_constant(Buffer *pool, Type type) {
    const Layout layout = layout_of(type);
    const size_t start = align_up(pool->length, layout.alignment);
    repeat(pool, 0, start - pool->length + layout.size);
    return start;
}
static Relocation *relocate(Checked *checked, size_t offset, size_t target, DataSource source,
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

typedef struct KeptLink KeptLink;
struct KeptLink {
    size_t field, target, addend;
    DataSource source;
    Layout layout;
    KeptBlock *block;
    KeptLink *next;
};
struct KeptBlock {
    Cells cells;
    Layout layout;
    size_t start, incoming;
    KeptLink *links;
    // A bit for each word of the block: whether `links` has it.
    uint64_t *linked;
    KeptBlock *next, *ready;
};
typedef struct Reached Reached;
struct Reached {
    KeptBlock *block;
    Type element;
    size_t offset, count;
    Reached *next;
};
typedef struct {
    Storage *storage;
    KeptBlock *blocks;
    Reached *open;
    const char *reason;
} Retention;

static bool refused(const Retention *keep) {
    return keep->reason || keep->storage->fault;
}
static KeptBlock kept_block(Arena *arena, Cells cells, Layout layout, size_t size) {
    const size_t count = size / 8 / 64 + 1;
    uint64_t *linked = NEW(arena, uint64_t, count);
    memset(linked, 0, count * sizeof *linked);
    return (KeptBlock){.cells = cells, .layout = layout, .linked = linked};
}
// Whether the reference at `offset` was kept before, as it is from here on.
static bool was_linked(const KeptBlock *block, size_t offset) {
    assert(offset % 8 == 0);
    uint64_t *bits = &block->linked[offset / 8 / 64];
    const uint64_t bit = UINT64_C(1) << (offset / 8 % 64);
    const bool was = *bits & bit;
    *bits |= bit;
    return was;
}
static bool is_number(Type type) {
    return !reference(type) && !pointer(type) && type.bits;
}
static void reach(Retention *keep, KeptBlock *block, size_t offset, Type element, size_t count) {
    if (count) {
        Reached *item = NEW(keep->storage->arena, Reached, 1);
        *item = (Reached){.block = block,
                          .element = element,
                          .offset = offset,
                          .count = count,
                          .next = keep->open};
        keep->open = item;
    }
}
static void retain_reference(Retention *keep, KeptBlock *block, size_t offset, Type type) {
    Storage *s = keep->storage;
    const Type of = *element_of(type);
    if (of.kind == DYN_TYPE || of.kind == FUNCTION_TYPE) {
        keep->reason =
            "` holds a `fn`, a `dyn` or a reference into itself, which no comptime value does";
        return;
    }
    const Cells at = cells_at(block->cells, offset);
    const Word word = get_word(s, at);
    const Type elem = of.kind == STR_TYPE     ? primitive("u8")
                      : of.kind == SLICE_TYPE ? *element_of(of)
                                              : of;
    const Layout part = layout_of(elem);
    const size_t count = unsized(of) ? (size_t)get_number(s, cells_at(at, 8), 8) : 1;
    if (part.size && count > SIZE_MAX / part.size) {
        storage_error(s, PAST_END);
    }
    // A pointer may lead anywhere, and a reference leads to a whole value, whatever made it.
    if (reference(type)) {
        (void)access_memory(s, word, laid_out(count * part.size, part.alignment), OBSERVE);
    }
    if (!word.address || s->fault) {
        return;
    }
    const StoredBlock to = stored_block(s, word);
    if (s->fault) {
        return;
    }
    KeptLink *link = NEW(s->arena, KeptLink, 1);
    *link = (KeptLink){.field = offset,
                       .target = to.data_start,
                       .source = to.source,
                       .addend = to.offset,
                       .layout = to.layout,
                       .next = block->links};
    block->links = link;
    if (to.data_start != SIZE_MAX) {
        return;
    }
    if (type.kind != SHARED_REF) {
        keep->reason = "` holds memory of the heap, which ends with its computing: `Box.leak` "
                       "gives what lives on";
        return;
    }
    if (!copyable(elem)) {
        keep->reason = combine(
            s->arena, "` refers to `", elem.name,
            "` that comptime code made, which is no data of the program, as it is not `Copy`");
        return;
    }
    KeptBlock *saved = *to.saved;
    if (!saved) {
        saved = NEW(s->arena, KeptBlock, 1);
        *saved = kept_block(s->arena, to.cells, laid_out(0, 1), to.layout.size);
        saved->next = keep->blocks;
        *to.saved = saved;
        keep->blocks = saved;
    }
    link->block = saved;
    saved->incoming++;
    const size_t end = to.offset + count * part.size;
    if (saved->layout.size < end) {
        saved->layout.size = end;
    }
    // The widest of its values', which the block may have been asked for with more than.
    if (saved->layout.alignment < part.alignment) {
        saved->layout.alignment = part.alignment;
    }
    reach(keep, saved, to.offset, elem, count);
}
static void retain_numbers(Retention *keep, Cells at, Type type, size_t count) {
    Storage *s = keep->storage;
    const size_t size = layout_of(type).size;
    if (!check_bytes(s, at, count * size) && s->fault == POINTER_AS_NUMBER) {
        s->fault = NO_FAULT;
        keep->reason = "` holds the address of a pointer, which is known as the program runs";
        return;
    }
    // Of some types not all that the bytes hold is a value.
    if (type.kind == BOOLEAN || type.kind == CHARACTER || type.bits != 8 * size) {
        for (size_t i = 0; i < count && !s->fault; i++) {
            (void)typed_bits(s, cells_at(at, i * size), type, size);
        }
    }
}
static void retain_item(Retention *keep, KeptBlock *block, size_t offset, Type type) {
    if (reference(type) || pointer(type)) {
        if (!was_linked(block, offset)) {
            retain_reference(keep, block, offset, type);
        }
    } else if (type.kind == FUNCTION_TYPE || is_closure(type)) {
        keep->reason =
            "` holds a `fn`, a `dyn` or a reference into itself, which no comptime value does";
    } else if (type.kind == ARRAY_TYPE) {
        reach(keep, block, offset, *element_of(type), array_length(type));
    } else if (record_if_any(type)) {
        const Record *r = record_of(type);
        size_t first = 0, count = r->count;
        if (type.kind == ENUM_TYPE) {
            const size_t tag = variant_index(r, block->cells.bytes + offset);
            if (tag >= r->variant_count) {
                storage_error(keep->storage, BAD_VALUE);
                return;
            }
            first = r->variants[tag].start;
            count = r->variants[tag].count;
        }
        for (size_t j = 0; j < count; j++) {
            const Member *m = &r->members[first + j];
            reach(keep, block, offset + m->offset, m->type, 1);
        }
    }
}
static bool retain_blocks(Checked *checked, KeptBlock *root, Retention *keep) {
    while (keep->open) {
        const Reached *item = keep->open;
        keep->open = item->next;
        const size_t stride = layout_of(item->element).size;
        // A zero-sized closure still has a type a constant may not retain.
        const size_t count = stride ? item->count : 1;
        if (is_number(item->element)) {
            retain_numbers(keep, cells_at(item->block->cells, item->offset), item->element, count);
        }
        for (size_t i = 0; i < count && !is_number(item->element) && !refused(keep); i++) {
            retain_item(keep, item->block, item->offset + i * stride, item->element);
        }
        if (refused(keep)) {
            return false;
        }
    }
    // References can lead through arbitrarily many allocations. The blocks reachable in
    // dependency order are exactly the ones that can be kept without a reference cycle.
    KeptBlock *ready = root;
    size_t seen = 0;
    while (ready) {
        KeptBlock *b = ready;
        ready = b->ready;
        ++seen;
        for (const KeptLink *link = b->links; link; link = link->next) {
            if (link->block && !--link->block->incoming) {
                link->block->ready = ready;
                ready = link->block;
            }
        }
    }
    Buffer *pool = &checked->constants;
    for (KeptBlock *b = keep->blocks; b; b = b->next) {
        if (!seen) {
            keep->reason =
                "` holds a `fn`, a `dyn` or a reference into itself, which no comptime value does";
            return false;
        }
        --seen;
        b->start = align_up(pool->length, b->layout.alignment);
        repeat(pool, 0, b->start - pool->length);
        const size_t length = b->layout.size;
        append(pool, (Text){.data = (const char *)b->cells.bytes, .length = length});
        b->layout.size = align_up(length, b->layout.alignment);
        repeat(pool, 0, b->layout.size - length);
    }
    for (const KeptBlock *b = keep->blocks; b; b = b->next) {
        for (const KeptLink *link = b->links; link; link = link->next) {
            const size_t start = link->block ? link->block->start : link->target;
            const Layout layout = link->block ? link->block->layout : link->layout;
            const size_t offset = b->start + link->field;
            write_bits((unsigned char *)pool->data + offset, 8, 0);
            relocate(checked, offset, start + link->addend, link->source, layout)->addend =
                link->addend;
        }
    }
    return true;
}
static Expr *refuse_value(const Function *f, const Retention *keep) {
    if (!keep->storage->fault) {
        const Item *item = f->constant->item;
        Syntax *syntax = f->module->syntax;
        diagnose(syntax, (Problem){.span = item->at->span,
                                   .text = combine(syntax->arena, "`", item->name, keep->reason)});
    }
    return NULL;
}
static Expr *keep_value(Checked *checked, const Function *f, Storage *s) {
    const Type type = f->result;
    Constant *constant = f->constant;
    Arena *arena = checked->program->arena;
    Expr *value = new_expr(arena, f->node, LITERAL, type, NULL);
    const Layout layout = layout_of(type);
    KeptBlock root = kept_block(s->arena, s->root, layout, layout.size);
    Retention keep = {.storage = s, .blocks = &root};
    if (is_number(type) || type.kind == UNIT) {
        retain_numbers(&keep, s->root, type, 1);
        if (refused(&keep)) {
            return refuse_value(f, &keep);
        }
        value->value.bits = read_bits(s->root.bytes, layout.size) & mask_of(type);
        return value;
    }
    if (type.kind == SHARED_REF && element_of(type)->kind == STR_TYPE) {
        const size_t length = (size_t)get_number(s, cells_at(s->root, 8), 8);
        const Word ptr = get_word(s, s->root);
        if (s->fault) {
            return NULL;
        }
        const Layout bytes = laid_out(length, 1);
        const Cells at = access_memory(s, ptr, bytes, OBSERVE);
        if (s->fault || !check_bytes(s, at, length)) {
            return NULL;
        }
        const Text found = {.data = (const char *)at.bytes, .length = length};
        // Code that is `unsafe` may give other bytes.
        if (utf8_valid(found)) {
            value->value.text = (Text){.data = copy_text(arena, found), .length = length};
            return value;
        }
    }
    reach(&keep, &root, 0, type, 1);
    if (!retain_blocks(checked, &root, &keep)) {
        return refuse_value(f, &keep);
    }
    constant->offset = root.start;
    // The root is the last of the blocks, so its references are the last that were added.
    constant->references = checked->relocations;
    for (const KeptLink *link = root.links; link; link = link->next) {
        constant->reference_count++;
    }
    value->kind = GLOBAL;
    value->named = constant;
    return value;
}
Expr *keep_result(Checked *checked, const Function *f) {
    const Constant *constant = f->constant;
    Storage *s = constant_storage(checked->machine);
    Expr *value = keep_value(checked, f, s);
    if (s->fault) {
        const char *name = constant->item->name;
        Syntax *syntax = f->module->syntax;
        Arena *arena = syntax->arena;
        const Span span = constant->item->at->span;
        diagnose(syntax,
                 (Problem){.span = span,
                           .text = combine(arena, "computing `", name,
                                           combine(arena, "`: ", undefined_message(s->fault), "")),
                           .note = "here",
                           .note_file = &constant->item->module->syntax->file,
                           .note_span = span});
        return NULL;
    }
    return value;
}
