#include "layout.h"
#include "base/bytes.h"
#include "frame.h"
#include "instance.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "type.h"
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
        return laid_out(16, 8);
    }
    if (type.kind == ARRAY_TYPE) {
        const Layout item = layout_of(*element_of(type));
        if (item.state == TOO_LARGE) {
            return item;
        }
        if (item.size && array_length(type) > INT64_MAX / item.size) {
            return (Layout){.alignment = item.alignment, .state = TOO_LARGE};
        }
        return (Layout){.size = item.size * array_length(type),
                        .alignment = item.alignment,
                        .state = parameter_if_any(type) ? NO_LAYOUT : item.state};
    }
    if (type.kind == UNIT || type.kind == NEVER) {
        return laid_out(0, 1);
    }
    if (!type.bits) {
        return (Layout){.alignment = 1};
    }
    const size_t bytes = type.bits <= 8 ? 1 : type.bits <= 16 ? 2 : type.bits <= 32 ? 4 : 8;
    return laid_out(bytes, bytes);
}
static Spare spare(Type type) {
    while (type.kind == ARRAY_TYPE && array_length(type)) {
        type = *element_of(type);
    }
    if (record_if_any(type)) {
        return record_of(type)->spare;
    }
    if (has_signature(type) || reference(type) || pointer(type)) {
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

// Lays out the fields as far as each is, and says whether all are.
static LayoutState fields(Record *r, size_t start, size_t count, Fields *out) {
    LayoutState state = LAID_OUT;
    size_t sizes[9] = {0};
    size_t length = 0, alignment = 1;
    for (size_t i = 0; i < count; ++i) {
        Member *field = &r->members[start + i];
        const Layout part = layout_of(field->type);
        if (part.state == TOO_LARGE || part.size > INT64_MAX - length) {
            return TOO_LARGE;
        }
        if (part.state == NO_LAYOUT) {
            state = NO_LAYOUT;
        }
        if (!part.alignment) {
            return state;
        }
        assert(part.alignment <= 8);
        if (part.alignment > alignment) {
            alignment = part.alignment;
        }
        if (r->c_layout) {
            length = align_up(length, part.alignment);
            if (length > INT64_MAX || part.size > INT64_MAX - length) {
                return TOO_LARGE;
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
    *out = (Fields){.layout = laid_out(length, alignment), .spare = best};
    return state;
}
static LayoutState enum_layout(Record *r, Layout *layout) {
    LayoutState state = LAID_OUT;
    size_t payloads = 0, holder = 0;
    Spare available = {0};
    for (size_t i = 0; i < r->variant_count; ++i) {
        const Variant *v = &r->variants[i];
        Fields row = {.layout = laid_out(0, 1)};
        const LayoutState own = fields(r, v->start, v->count, &row);
        if (own == TOO_LARGE) {
            return own;
        }
        if (own == NO_LAYOUT) {
            state = own;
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
        return state;
    }
    const Type position = tag_type(r);
    assert(position.bits <= 32);
    const Layout tag = layout_of(position);
    const size_t offset = align_up(layout->size, tag.alignment);
    if (offset > INT64_MAX - tag.size) {
        return TOO_LARGE;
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
    return state;
}
bool incomplete_layout(Type type) {
    while (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE) {
        type = *element_of(type);
    }
    return type.kind == UNKNOWN || (record_if_any(type) && record_of(type)->incomplete);
}
bool told_too_large(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    return record_if_any(type) && record_of(type)->size_report != NO_SIZE_REPORT;
}
LayoutState layout_fields(Record *record) {
    Layout layout = {.alignment = 1};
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
        return NO_LAYOUT;
    }
    if (record->variant_count) {
        layout.state = enum_layout(record, &layout);
    } else {
        Fields shape = {.layout = layout};
        const LayoutState state = fields(record, 0, record->count, &shape);
        layout = shape.layout;
        layout.state = state;
        // A closure that waits writes over what it captured, and another thread may change what a
        // UnsafeCell holds while the tag is read. As compiler/hype/sema/AGENTS.md has it.
        if (!record->closure &&
            !is_lang((Type){.kind = STRUCT_TYPE, .data.record = record}, LI_UNSAFE_CELL)) {
            record->spare = shape.spare;
        }
    }
    layout.size = align_up(layout.size, layout.alignment);
    if (record->closure && record->closure->waits && layout.state == LAID_OUT) {
        const Layout room =
            record->run ? record->run->layout : laid_out(ASYNC_STATE_BYTES, ASYNC_STATE_BYTES);
        if (!extend_frame(&layout, room, &record->run_offset)) {
            layout.state = TOO_LARGE;
        }
        layout.size = align_up(layout.size, layout.alignment);
    }
    if (layout.size > INT64_MAX) {
        layout.state = TOO_LARGE;
    }
    if (layout.state == TOO_LARGE) {
        layout.size = 0;
        for (size_t i = 0; i < record->count; ++i) {
            if (told_too_large(record->members[i].type)) {
                record->size_report = IN_FIELD;
                break;
            }
        }
    }
    record->layout = layout;
    return layout.state;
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
