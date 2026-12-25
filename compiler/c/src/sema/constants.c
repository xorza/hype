#include "base/bytes.h"
#include "comptime.h"
#include "interpret.h"
#include "lower.h"
#include <assert.h>
#include <string.h>

static size_t store_constant(Buffer *pool, Type type) {
    const Layout layout = layout_of(type);
    const size_t start = align_up(pool->length, layout.alignment);
    repeat(pool, 0, start - pool->length + layout.size);
    return start;
}
static void relocate(Checked *checked, size_t offset, size_t target, const Expr *referent) {
    Relocation *r = NEW(checked->constants.arena, Relocation, 1);
    *r = (Relocation){
        .offset = offset, .target = target, .referent = referent, .next = checked->relocations};
    checked->relocations = r;
}
bool promotable(const Expr *e) {
    if (e->kind == CLOSURE) {
        return !e->first;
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

static void store(Builder *b, const Expr *e, size_t offset) {
    Buffer *pool = &b->checked->constants;
    if (e->kind == GLOBAL) {
        const size_t start = e->named->offset;
        const size_t size = layout_of(e->type).size;
        if (size) {
            memcpy(pool->data + offset, pool->data + start, size);
        }
        for (const Relocation *r = b->checked->relocations; r; r = r->next) {
            if (r->offset >= start && r->offset - start < size) {
                relocate(b->checked, offset + (r->offset - start), r->target, r->referent);
            }
        }
    } else if (e->kind == BORROW || e->kind == UNSIZE) {
        const Expr *value = e->kind == UNSIZE ? e->first->first : e->first;
        const size_t target = promote(b, value);
        relocate(b->checked, offset, target, value);
        if (e->kind == UNSIZE) {
            write_bits((unsigned char *)pool->data + offset + 8, 8, value->type.count);
        }
    } else if (e->kind != LITERAL) {
        if (e->kind == VARIANT) {
            const Record *r = e->type.record;
            uint64_t tag = 0;
            if (tag_bits(r, e->value.variant->index, &tag)) {
                write_bits((unsigned char *)pool->data + offset + r->tag.offset, r->tag.width, tag);
            }
        }
        size_t index = field_start(e);
        for (const Expr *child = e->first; child; child = child->next) {
            const size_t field = child->label ? child->label->index : index++;
            store(b, child, offset + field_offset(e->type, field));
        }
    } else if (reference(e->type)) {
        const Text text = e->value.text;
        relocate(b->checked, offset, pool->length, e);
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
size_t promote(Builder *b, const Expr *e) {
    if (e->kind == GLOBAL) {
        return e->named->offset;
    }
    const size_t start = store_constant(&b->checked->constants, e->type);
    store(b, e, start);
    return start;
}

static bool data_offset(uint64_t address, size_t limit, size_t *offset) {
    if (address < FIRST_ADDRESS + STACK_BYTES || address - (FIRST_ADDRESS + STACK_BYTES) > limit) {
        return false;
    }
    *offset = (size_t)address - (FIRST_ADDRESS + STACK_BYTES);
    return true;
}
static bool keep_refs(Checked *checked, Type type, size_t start, size_t limit) {
    if (!holds_reference(type)) {
        return true;
    }
    unsigned char *bytes = (unsigned char *)checked->constants.data + start;
    if (reference(type)) {
        size_t target = 0;
        if (!data_offset(read_bits(bytes, 8), limit, &target) || type.kind == MUT_REF) {
            return false;
        }
        const Type of = *type.element;
        const size_t stride =
            of.kind == STR_TYPE ? 1 : layout_of(of.kind == SLICE_TYPE ? *of.element : of).size;
        const size_t count = unsized(of) ? (size_t)read_bits(bytes + 8, 8) : 1;
        if (stride && count > (limit - target) / stride) {
            return false;
        }
        write_bits(bytes, 8, 0);
        relocate(checked, start, target, NULL);
        return true;
    }
    if (type.kind == ARRAY_TYPE) {
        const size_t stride = layout_of(*type.element).size;
        if (!stride) {
            return true;
        }
        for (size_t j = 0; j < type.count; ++j) {
            if (!keep_refs(checked, *type.element, start + j * stride, limit)) {
                return false;
            }
        }
        return true;
    }
    const Record *r = type.record;
    assert(r);
    size_t first = 0, count = r->count;
    if (type.kind == ENUM_TYPE) {
        const size_t tag = variant_index(r, bytes);
        if (tag >= r->variant_count) {
            return false;
        }
        first = r->variants[tag].start;
        count = r->variants[tag].count;
    }
    for (size_t j = 0; j < count; ++j) {
        const Member *m = &r->members[first + j];
        if (!keep_refs(checked, m->type, start + m->offset, limit)) {
            return false;
        }
    }
    return true;
}

Expr *keep_result(Checker *c, const unsigned char *bytes) {
    const Type type = c->function->result;
    Constant *constant = c->function->constant;
    Expr *value = make_expr(c, c->function->node, LITERAL, type, NULL);
    const size_t size = layout_of(type).size;
    if ((!reference(type) && type.bits) || type.kind == UNIT) {
        value->value.bits = read_bits(bytes, size) & mask_of(type);
        return value;
    }
    Buffer *pool = &c->checked->constants;
    const size_t limit = pool->length;
    if (type.kind == SHARED_REF && type.element->kind == STR_TYPE) {
        size_t start = 0;
        const size_t length = (size_t)read_bits(bytes + 8, 8);
        if (data_offset(read_bits(bytes, 8), limit, &start) && length <= limit - start) {
            value->value.text = (Text){pool->data + start, length};
            return value;
        }
    } else {
        const size_t offset = store_constant(pool, type);
        if (size) {
            memcpy(pool->data + offset, bytes, size);
        }
        if (keep_refs(c->checked, type, offset, limit)) {
            constant->offset = offset;
            value->kind = GLOBAL;
            value->named = constant;
            return value;
        }
    }
    diagnose(c->syntax, (Problem){.span = constant->item->at->span,
                                  .text = combine(c->arena, "`", constant->item->name,
                                                  "` holds a `fn`, a `dyn` or a reference into "
                                                  "itself, which no comptime value does")});
    return NULL;
}
