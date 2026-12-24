#include "type.h"
#include <assert.h>

bool unsized(Type type) {
    return type.kind == STR_TYPE || type.kind == SLICE_TYPE ||
           (type.kind == TYPE_PARAM && type.parameter->unsized);
}
size_t align_up(size_t size, size_t alignment) {
    assert(alignment);
    assert((alignment & (alignment - 1)) == 0);
    return (size + alignment - 1) & ~(alignment - 1);
}
Layout layout_of(Type type) {
    if (type.record) {
        return type.record->layout;
    }
    if ((reference(type) || pointer(type)) && unsized(*type.element)) {
        return (Layout){16, 8};
    }
    if (type.kind == ARRAY_TYPE) {
        const Layout item = layout_of(*type.element);
        const size_t bytes =
            item.size && type.count > INT64_MAX / item.size ? SIZE_MAX : item.size * type.count;
        return (Layout){bytes, item.alignment};
    }
    if (!type.bits) {
        return (Layout){0, 1};
    }
    const size_t bytes = type.bits <= 8 ? 1 : type.bits <= 16 ? 2 : type.bits <= 32 ? 4 : 8;
    return (Layout){bytes, bytes};
}
static bool fields(Member *members, size_t count, Layout *result) {
    Layout layout = {0, 1};
    for (size_t index = 0; index < count; index++) {
        Member *field = &members[index];
        const Layout part = layout_of(field->type);
        if (!part.alignment) {
            return false;
        }
        field->offset = align_up(layout.size, part.alignment);
        if (field->offset > INT64_MAX || part.size > INT64_MAX - field->offset) {
            return false;
        }
        layout.size = field->offset + part.size;
        if (part.alignment > layout.alignment) {
            layout.alignment = part.alignment;
        }
    }
    *result = layout;
    return true;
}
bool layout_fields(Record *record) {
    Layout layout = {0, 1};
    if (!record->variant_count) {
        if (!fields(record->members, record->count, &layout)) {
            return false;
        }
    } else {
        const Layout tag = layout_of(tag_type(record));
        for (size_t i = 0; i < record->variant_count; ++i) {
            const Variant *v = &record->variants[i];
            Layout row = {0, 1};
            if (!fields(v->count ? record->members + v->start : NULL, v->count, &row)) {
                return false;
            }
            if (row.alignment > layout.alignment) {
                layout.alignment = row.alignment;
            }
            if (row.size > layout.size) {
                layout.size = row.size;
            }
        }
        const size_t base = align_up(tag.size, layout.alignment);
        if (layout.size > INT64_MAX - base) {
            return false;
        }
        layout.size += base;
        if (tag.alignment > layout.alignment) {
            layout.alignment = tag.alignment;
        }
        for (size_t j = 0; j < record->count; ++j) {
            record->members[j].offset += base;
        }
    }
    layout.size = align_up(layout.size, layout.alignment);
    record->layout = layout;
    return layout.size <= INT64_MAX;
}
