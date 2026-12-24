#include "base/bytes.h"
#include "lower.h"

static size_t store_constant(Buffer *pool, Type type) {
    const Layout layout = layout_of(type);
    const size_t start = align_up(pool->length, layout.alignment);
    repeat(pool, 0, start - pool->length + layout.size);
    return start;
}
bool promotable(const Expr *e) {
    if (e->kind == LITERAL) {
        return true;
    }
    if ((e->kind != ARRAY && e->kind != TUPLE && e->kind != STRUCT) || needs_drop(e->type)) {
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
    if (e->kind != LITERAL) {
        size_t index = 0;
        for (const Expr *child = e->first; child; child = child->next) {
            const size_t field = child->label ? child->label->index : index++;
            store(b, child, offset + field_offset(e->type, field));
        }
    } else if (reference(e->type)) {
        const Text text = e->value.text;
        Relocation *r = NEW(b->arena, Relocation, 1);
        *r = (Relocation){offset, pool->length, b->checked->relocations};
        b->checked->relocations = r;
        write_bits((unsigned char *)pool->data + offset + 8, 8, text.length);
        append(pool, text);
    } else {
        const size_t bytes = layout_of(e->type).size;
        if (bytes) {
            write_bits((unsigned char *)pool->data + offset, bytes, e->value.bits);
        }
    }
}
size_t promote(Builder *b, const Expr *e) {
    const size_t start = store_constant(&b->checked->constants, e->type);
    store(b, e, start);
    return start;
}
