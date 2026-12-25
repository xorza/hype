#include "base/bytes.h"
#include "lang.h"
#include <assert.h>

bool unsized(Type type) {
    return type.kind == FUNCTION_TYPE || type.kind == DYN_TYPE || type.kind == STR_TYPE ||
           type.kind == SLICE_TYPE || (type.kind == TYPE_PARAM && type_parameter(type)->unsized);
}
size_t align_up(size_t size, size_t alignment) {
    assert(alignment);
    assert((alignment & (alignment - 1)) == 0);
    return (size + alignment - 1) & ~(alignment - 1);
}
Layout layout_of(Type type) {
    if (record_if_any(type)) {
        return record_of(type)->layout;
    }
    if (type.kind == FUNCTION_TYPE ||
        ((reference(type) || pointer(type)) && unsized(*element_of(type)))) {
        return (Layout){16, 8};
    }
    if (type.kind == ARRAY_TYPE) {
        const Layout item = layout_of(*element_of(type));
        const size_t bytes = item.size && array_length(type) > INT64_MAX / item.size
                                 ? SIZE_MAX
                                 : item.size * array_length(type);
        return (Layout){bytes, item.alignment};
    }
    if (!type.bits) {
        return (Layout){0, 1};
    }
    const size_t bytes = type.bits <= 8 ? 1 : type.bits <= 16 ? 2 : type.bits <= 32 ? 4 : 8;
    return (Layout){bytes, bytes};
}
static Spare spare(Type type) {
    while (type.kind == ARRAY_TYPE && array_length(type)) {
        type = *element_of(type);
    }
    if (record_if_any(type)) {
        return record_of(type)->spare;
    }
    if (type.kind == FUNCTION_TYPE || reference(type) || pointer(type)) {
        return (Spare){.width = 8, .count = 1};
    }
    if (type.kind == BOOLEAN) {
        return (Spare){.width = 1, .first = 2, .count = 254};
    }
    if (type.kind == CHARACTER) {
        return (Spare){.width = 4, .first = 0x110000, .count = UINT64_C(0x100000000) - 0x110000};
    }
    if (type.kind == SIGNED || type.kind == UNSIGNED) {
        const size_t width = layout_of(type).size;
        if (type.bits < 8 * width) {
            const uint64_t values = UINT64_C(1) << type.bits;
            const uint64_t mask = UINT64_MAX >> (64 - 8 * width);
            return (Spare){.width = width,
                           .first = type.kind == SIGNED ? values / 2 : values,
                           .count = mask - values + 1};
        }
    }
    return (Spare){0};
}

typedef struct {
    Layout layout;
    Spare spare;
} Fields;

static bool fields(Record *r, size_t start, size_t count, Fields *out) {
    size_t sizes[9] = {0};
    size_t length = 0, alignment = 1;
    for (size_t i = 0; i < count; ++i) {
        Member *field = &r->members[start + i];
        const Layout part = layout_of(field->type);
        if (!part.alignment || part.size > INT64_MAX - length) {
            return false;
        }
        assert(part.alignment <= 8);
        if (part.alignment > alignment) {
            alignment = part.alignment;
        }
        if (r->c_layout) {
            length = align_up(length, part.alignment);
            if (length > INT64_MAX || part.size > INT64_MAX - length) {
                return false;
            }
            field->offset = length;
        } else {
            field->offset = sizes[part.alignment];
            sizes[part.alignment] += part.size;
        }
        length += part.size;
    }
    // Each alignment group starts at the end of all larger groups.
    size_t before = 0;
    for (size_t align = alignment; align; align /= 2) {
        const size_t bytes = sizes[align];
        sizes[align] = before;
        before += bytes;
    }
    Spare best = {0};
    for (size_t i = 0; i < count; ++i) {
        Member *field = &r->members[start + i];
        if (!r->c_layout) {
            field->offset += sizes[layout_of(field->type).alignment];
        }
        Spare available = spare(field->type);
        if (available.count > best.count) {
            best = available;
            best.offset += field->offset;
        }
    }
    *out = (Fields){.layout = {length, alignment}, .spare = best};
    return true;
}
static bool enum_layout(Record *r, Layout *layout) {
    size_t payloads = 0, holder = 0;
    Spare available = {0};
    for (size_t i = 0; i < r->variant_count; ++i) {
        const Variant *v = &r->variants[i];
        Fields row;
        if (!fields(r, v->start, v->count, &row)) {
            return false;
        }
        if (row.layout.alignment > layout->alignment) {
            layout->alignment = row.layout.alignment;
        }
        if (row.layout.size > layout->size) {
            layout->size = row.layout.size;
        }
        if (row.layout.size) {
            ++payloads;
            holder = i;
            available = row.spare;
        }
    }
    const size_t others = r->variant_count - 1;
    if (payloads == 1 && others && others <= available.count) {
        r->tag = (EnumTag){.width = available.width,
                           .offset = available.offset,
                           .holder = holder,
                           .first = available.first};
        available.first += others;
        available.count -= others;
        r->spare = available;
        return true;
    }
    const Type position = tag_type(r);
    assert(position.bits <= 32);
    const Layout tag = layout_of(position);
    const size_t offset = align_up(layout->size, tag.alignment);
    if (offset > INT64_MAX - tag.size) {
        return false;
    }
    r->tag = (EnumTag){.width = tag.size, .offset = offset, .holder = SIZE_MAX};
    const uint64_t range = UINT64_C(1) << position.bits;
    r->spare = (Spare){.width = tag.size,
                       .offset = offset,
                       .first = r->variant_count,
                       .count = range - r->variant_count};
    layout->size = offset + tag.size;
    if (tag.alignment > layout->alignment) {
        layout->alignment = tag.alignment;
    }
    return true;
}
bool incomplete_layout(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    return type.kind == UNKNOWN || (record_if_any(type) && record_of(type)->incomplete);
}
bool layout_fields(Record *record) {
    Layout layout = {0, 1};
    for (size_t i = 0; i < record->count; ++i) {
        if (incomplete_layout(record->members[i].type)) {
            record->incomplete = true;
            break;
        }
    }
    if (record->invalid_fields) {
        record->incomplete = true;
    }
    if (record->incomplete) {
        record->layout = layout;
        return true;
    }
    if (record->variant_count) {
        if (!enum_layout(record, &layout)) {
            return false;
        }
    } else {
        Fields shape;
        if (!fields(record, 0, record->count, &shape)) {
            return false;
        }
        layout = shape.layout;
        // Another thread can change the bytes inside Shared during a tag read.
        if (!is_lang((Type){.kind = STRUCT_TYPE, .data.record = record}, LI_SHARED)) {
            record->spare = shape.spare;
        }
    }
    layout.size = align_up(layout.size, layout.alignment);
    record->layout = layout;
    return layout.size <= INT64_MAX;
}
bool tag_bits(const Record *r, size_t variant, uint64_t *out) {
    const EnumTag tag = r->tag;
    assert(variant < r->variant_count);
    if (tag.holder == variant) {
        return false;
    }
    if (tag.holder == SIZE_MAX) {
        *out = variant;
    } else {
        const size_t index = (variant + r->variant_count - tag.holder - 1) % r->variant_count;
        *out = tag.first + index;
    }
    return true;
}
size_t variant_index(const Record *r, const unsigned char *bytes) {
    const EnumTag tag = r->tag;
    const uint64_t raw = read_bits(bytes + tag.offset, tag.width);
    if (tag.holder == SIZE_MAX) {
        return (size_t)raw;
    }
    const uint64_t relative = raw - tag.first;
    if (relative >= r->variant_count - 1) {
        return tag.holder;
    }
    return (tag.holder + 1 + (size_t)relative) % r->variant_count;
}
