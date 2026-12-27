#include "frame.h"
#include <stdlib.h>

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

bool holds_room(const Mir *mir) {
    for (const Local *l = mir->locals; l; l = l->next) {
        if (names_room(l->type)) {
            return true;
        }
    }
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind == QUERY_LAYOUT && names_room(i->args[0].type)) {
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
size_t param_offset(const Binding *params, size_t index) {
    Layout given = laid_out(ASYNC_STATE_BYTES, ASYNC_STATE_BYTES);
    size_t offset = 0;
    for (size_t i = 0; i <= index; ++i) {
        const Type t = params[i].type;
        const Layout part = lent_to_run(t) ? laid_out(8, 8) : layout_of(t);
        if (!extend_frame(&given, part, &offset)) {
            abort();
        }
    }
    return offset;
}
size_t result_offset(Type result) {
    return align_up(ASYNC_STATE_BYTES, layout_of(result).alignment);
}
