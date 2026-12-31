#include "frame.h"
#include "layout.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"

bool names_room(Type type) {
    while (element_if_any(type)) {
        type = *element_of(type);
    }
    const Record *r = record_if_any(type);
    if (!r) {
        return false;
    }
    if (r->closure && r->closure->waits) {
        return true;
    }
    for (size_t j = 0; j < r->generics.count; ++j) {
        if (names_room(r->generics.args[j].type)) {
            return true;
        }
    }
    if (type.kind == TUPLE_TYPE || r->closure) {
        for (size_t j = 0; j < r->count; ++j) {
            if (names_room(r->members[j].type)) {
                return true;
            }
        }
    }
    return false;
}

bool extend_frame(Layout *layout, Layout part, size_t *offset) {
    if (part.state != LAID_OUT) {
        return false;
    }
    const size_t start = align_up(layout->size, part.alignment);
    if (start > INT64_MAX || part.size > INT64_MAX - start) {
        return false;
    }
    *offset = start;
    layout->size = start + part.size;
    if (layout->alignment < part.alignment) {
        layout->alignment = part.alignment;
    }
    return true;
}

bool lent_to_run(Type type) {
    return is_closure(type) || layout_of(type).size > GIVEN_BYTES_MAX;
}
size_t result_offset(Type result) {
    return align_up(ASYNC_STATE_BYTES, layout_of(result).alignment);
}
