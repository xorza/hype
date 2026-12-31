#include "operands.h"
#include "sema/mir/mir.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/value/integer.h"
#include "source/text.h"
#include "storage.h"
#include <assert.h>

typedef struct {
    Word address;
    size_t offset;
    bool indirect;
} Location;

Cells local_cells(const Stack *stack, const Mir *mir, size_t slot) {
    assert(slot < mir->count);
    return cells_at(stack->frame->cells, mir->offsets[slot]);
}
static size_t read_index(const Stack *stack, const Mir *mir, size_t slot) {
    return (size_t)get_number(stack->storage, local_cells(stack, mir, slot), 8);
}
static Word shifted(Storage *s, Location position) {
    return move_pointer(s, position.address, 1, position.offset, PTR_ADD);
}
static Cells local_part(const Stack *stack, const Mir *mir, size_t slot, size_t offset,
                        size_t width) {
    assert(slot < mir->count);
    const size_t size = mir->layouts[slot].size;
    if (offset > size || width > size - offset) {
        storage_error(stack->storage, PAST_END);
        return (Cells){0};
    }
    return cells_at(stack->frame->cells, mir->offsets[slot] + offset);
}
static Cells access_location(const Stack *stack, const Mir *mir, size_t slot, Location location,
                             Layout layout, AccessMode mode) {
    Storage *s = stack->storage;
    if (s->fault) {
        return (Cells){0};
    }
    if (location.indirect) {
        const Word address = shifted(s, location);
        return access_memory(s, address, layout, mode);
    }
    return local_part(stack, mir, slot, location.offset, layout.size);
}
static Location locate(const Stack *stack, const Mir *mir, size_t slot, const Projection *field) {
    if (!field) {
        return (Location){0};
    }
    Location parent = field->parent ? locate(stack, mir, slot, field->parent) : (Location){0};
    Storage *s = stack->storage;
    if (field->kind == DEREF_PATH) {
        const Cells at = access_location(stack, mir, slot, parent, laid_out(8, 8), OBSERVE);
        const Word ptr = get_word(s, at);
        return (Location){.address = ptr, .indirect = true};
    }
    const bool fixed = field->kind == FIELD_PATH || field->kind == BYTE_PATH;
    const size_t stride = fixed ? 1 : stride_of(field);
    const size_t index =
        fixed ? member_offset(field) : read_index(stack, mir, field->step.range.start);
    if (stride && index > (SIZE_MAX - parent.offset) / stride) {
        storage_error(s, PAST_END);
        return (Location){0};
    }
    parent.offset += index * stride;
    return parent;
}
Cells place_cells(const Stack *stack, const Mir *mir, size_t slot, const Projection *field,
                  Layout layout, AccessMode mode) {
    if (!field) {
        return stack->storage->fault ? (Cells){0} : local_part(stack, mir, slot, 0, layout.size);
    }
    const Location location = locate(stack, mir, slot, field);
    return access_location(stack, mir, slot, location, layout, mode);
}
Word address_of(const Stack *stack, const Mir *mir, const Operand *of) {
    Location location = locate(stack, mir, of->slot, of->field);
    Storage *s = stack->storage;
    if (!location.indirect) {
        location.address = borrow_local(s, &stack->frame->locals, of->slot,
                                        local_cells(stack, mir, of->slot), mir->layouts[of->slot]);
    }
    return shifted(s, location);
}
size_t sequence_length(const Stack *stack, const Mir *mir, const Operand *of) {
    if (of->type.kind == ARRAY_TYPE) {
        return array_length(of->type);
    }
    const Projection *field = of->field;
    assert(field);
    if (field->kind == RANGE_PATH) {
        return read_index(stack, mir, field->step.range.end) -
               read_index(stack, mir, field->step.range.start);
    }
    assert(field->kind == DEREF_PATH);
    const Cells descriptor =
        place_cells(stack, mir, of->slot, field->parent, laid_out(16, 8), OBSERVE);
    return (size_t)get_number(stack->storage, cells_at(descriptor, 8), 8);
}
static Cells source_of(const Mir *mir, const Stack *stack, const Operand *op, Layout layout) {
    if (op->kind == TEXT_OPERAND) {
        Storage *s = stack->storage;
        if (op->value > s->constant_length || layout.size > s->constant_length - op->value) {
            storage_error(s, PAST_END);
            return (Cells){0};
        }
        return cells_at(s->constants, (size_t)op->value);
    }
    return place_cells(stack, mir, op->slot, op->field, layout, OBSERVE);
}
Word operand_word(const Mir *mir, const Stack *stack, const Operand *op) {
    if (op->slot == SIZE_MAX && op->kind != TEXT_OPERAND) {
        return (Word){.bits = op->value};
    }
    const Cells at = source_of(mir, stack, op, laid_out(8, 8));
    return get_word(stack->storage, at);
}
uint64_t typed_bits(Storage *s, Cells at, Type type, size_t size) {
    const uint64_t raw = get_number(s, at, size), bits = raw & mask_of(type);
    // The bits of its bytes past the type's own say its sign alone.
    const unsigned above = 64U - 8U * (unsigned)size;
    if ((size && raw != (stored_bits(type, bits) << above) >> above) ||
        (type.kind == BOOLEAN && raw > 1) ||
        (type.kind == CHARACTER && (raw > 0x10ffff || (raw >= 0xd800 && raw <= 0xdfff)))) {
        storage_error(s, BAD_VALUE);
    }
    return bits;
}
uint64_t read_value(const Mir *mir, const Stack *stack, const Operand *op) {
    if (op->slot == SIZE_MAX && op->kind != TEXT_OPERAND) {
        return op->value;
    }
    const Layout layout = layout_of(op->type);
    const Cells at = source_of(mir, stack, op, layout);
    return typed_bits(stack->storage, at, op->type, layout.size);
}
Text text_value(const Mir *mir, const Stack *stack, const Operand *op) {
    const Cells descriptor = source_of(mir, stack, op, laid_out(16, 8));
    Storage *s = stack->storage;
    const Word ptr = get_word(s, descriptor);
    const size_t length = (size_t)get_number(s, cells_at(descriptor, 8), 8);
    const Cells bytes = access_memory(s, ptr, laid_out(length, 1), OBSERVE);
    if (!check_bytes(s, bytes, length)) {
        return (Text){0};
    }
    return (Text){.data = (const char *)bytes.bytes, .length = length};
}
void copy_value(Cells dest, const Mir *mir, const Stack *stack, const Operand *value) {
    const Layout layout = layout_of(value->type);
    if (!layout.size) {
        return;
    }
    if (value->slot == SIZE_MAX && value->kind != TEXT_OPERAND) {
        put_number(dest, layout.size, stored_bits(value->type, value->value));
        return;
    }
    const Cells from = source_of(mir, stack, value, layout);
    if (stack->storage->fault) {
        return;
    }
    if (layout.size == 8 &&
        (pointer(value->type) || reference(value->type) || address_sized(value->type))) {
        const Word word = get_word(stack->storage, from);
        put_word(dest, word);
    } else if (value->type.bits && layout.size <= 8) {
        const uint64_t bits = typed_bits(stack->storage, from, value->type, layout.size);
        put_number(dest, layout.size, stored_bits(value->type, bits));
    } else {
        transfer(stack->storage, dest, from, layout.size);
    }
}
