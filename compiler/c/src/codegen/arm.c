#include "arm.h"
#include <assert.h>
#include <stdlib.h>

struct ArmFix {
    size_t at;
    const size_t *base;
    size_t offset;
    enum { ADDRESS_FIX, JUMP_FIX, CALL_FIX } kind;
    unsigned reg;
    ArmFix *next;
};

void inst(Arm *a, uint32_t bits) {
    little(a->code, bits, 4);
}
void immediate(Arm *a, unsigned reg, uint64_t bits) {
    uint32_t op = 0xd2800000;
    for (unsigned shift = 0; shift < 64; shift += 16) {
        const uint32_t part = (uint32_t)(bits >> shift) & 0xffffU;
        if (part || (!shift && !bits)) {
            inst(a, op | (shift << 17U) | (part << 5U) | reg);
            op = 0xf2800000;
        }
    }
}
static void fix(Arm *a, ArmFix item) {
    ArmFix *f = NEW(a->code->arena, ArmFix, 1);
    *f = item;
    f->at = a->code->length;
    f->next = a->fixes;
    a->fixes = f;
    inst(a, 0);
    if (f->kind == ADDRESS_FIX) {
        inst(a, 0);
    }
}
bool arm_finish(const Arm *a, const Checked *checked, const bool *reachable) {
    Buffer *out = a->code;
    for (const ArmFix *f = a->fixes; f; f = f->next) {
        const size_t to = (f->base ? *f->base : 0) + f->offset;
        if (f->kind == ADDRESS_FIX) {
            const size_t delta = to / 4096 - f->at / 4096;
            if (delta + 0x100000 > 0x1fffff) {
                return false;
            }
            patch(out, f->at,
                  0x90000000U | ((delta & 3U) << 29U) | (((delta >> 2U) & 0x7ffffU) << 5U) | f->reg,
                  4);
            patch(out, f->at + 4, 0x91000000U | ((to % 4096) << 10U) | (f->reg << 5U) | f->reg, 4);
        } else {
            const size_t delta = to - f->at;
            if (delta % 4 || delta + 0x8000000 >= 0x10000000) {
                return false;
            }
            const uint32_t op = f->kind == CALL_FIX ? 0x94000000U : 0x14000000U;
            patch(out, f->at, op | ((delta >> 2U) & 0x3ffffffU), 4);
        }
    }
    patch_tables(out, checked, a->data, a->entries, reachable);
    return true;
}

static void jump(Arm *a, const BasicBlock *block) {
    fix(a, (ArmFix){.base = &a->blocks[block->id], .kind = JUMP_FIX});
}
static void call(Arm *a, size_t index) {
    fix(a, (ArmFix){.base = &a->entries[index], .kind = CALL_FIX});
}

static void service(Arm *a, size_t index) {
    if (a->os == OS_LINUX) {
        immediate(a, 8, index == 0 ? 93 : 64);
        inst(a, 0xd4000001);
    } else {
        fix(a, (ArmFix){.base = &a->imports, .offset = index * 8, .kind = ADDRESS_FIX, .reg = 16});
        inst(a, 0xf9400210);
        inst(a, 0xd63f0200);
    }
}

void arm_trap(Arm *a, const Instruction *i, Condition condition, Trap trap) {
    if (i->kind == INTRINSIC && i->at->value.operation.op == FITS) {
        // csel w8, wzr, w8, condition clears the result on any failed check.
        inst(a, 0x1a8803e8U | ((unsigned)condition << 12U));
        return;
    }
    Buffer *out = a->code;
    const size_t at = out->length;
    inst(a, 0);
    immediate(a, 0, 2);
    size_t *message = NEW(out->arena, size_t, 1);
    fix(a, (ArmFix){.base = message, .kind = ADDRESS_FIX, .reg = 1});
    const size_t length = out->length;
    inst(a, 0);
    inst(a, 0);
    service(a, 1);
    immediate(a, 0, 101);
    service(a, 0);
    *message = out->length;
    trap_text(out, a->function, i->at, trap);
    const size_t size = out->length - *message;
    patch(out, length, 0xd2800002U | ((size & 0xffffU) << 5U), 4);
    patch(out, length + 4, 0xf2a00002U | ((size >> 16U) << 5U), 4);
    repeat(out, 0, align_up(out->length, 4) - out->length);
    patch(out, at, 0x54000000U | ((out->length - at) << 3U) | (condition ^ 1U), 4);
}

static void local_address(Arm *a, unsigned reg, size_t slot) {
    const Mir *mir = a->function->mir;
    const size_t distance = mir->frame_size - mir->offsets[slot];
    if (distance <= 4095) {
        inst(a, 0xd10003a0U | ((uint32_t)distance << 10U) | reg);
    } else {
        immediate(a, 12, distance);
        inst(a, 0xcb0c03a0U | reg);
    }
}
static void address(Arm *a, size_t slot, const Projection *field) {
    if (!field) {
        local_address(a, 9, slot);
        return;
    }
    address(a, slot, field->parent);
    if (field->kind == DEREF_PATH) {
        inst(a, 0xf9400129);
    } else if (field->kind == FIELD_PATH) {
        if (field->member->offset) {
            immediate(a, 12, field->member->offset);
            inst(a, 0x8b0c0129);
        }
    } else {
        local_address(a, 11, field->start);
        inst(a, 0xf940016b);
        immediate(a, 12, stride_of(field));
        inst(a, 0x9b0c7d6b);
        inst(a, 0x8b0b0129);
    }
}

static void data_address(Arm *a, size_t offset) {
    fix(a, (ArmFix){.base = &a->data, .offset = offset, .kind = ADDRESS_FIX, .reg = 9});
}
void arm_operand_address(Arm *a, Operand value) {
    if (value.literal) {
        data_address(a, value.value);
    } else {
        address(a, value.slot, value.field);
    }
}
static uint32_t size_code(size_t bytes) {
    switch (bytes) {
    case 1:
        return 0;
    case 2:
        return 1U << 30U;
    case 4:
        return 2U << 30U;
    case 8:
        break;
    default:
        abort();
    }
    return 3U << 30U;
}
void arm_narrow(Arm *a, unsigned reg, Type type) {
    if (type.bits && type.bits < 64) {
        const uint32_t op = type.kind == SIGNED ? 0x93400000U : 0xd3400000U;
        inst(a, op | ((type.bits - 1) << 10U) | (reg << 5U) | reg);
    }
}
void arm_load(Arm *a, unsigned reg, Operand value) {
    const Type type = value.type;
    const size_t size = layout_of(type).size;
    if (value.slot == SIZE_MAX || !size) {
        immediate(a, reg, stored_bits(type, value.value));
        return;
    }
    address(a, value.slot, value.field);
    inst(a, 0x39400120U | size_code(size) | reg);
    if (type.kind == SIGNED || type.kind == UNSIGNED) {
        arm_narrow(a, reg, type);
    }
}
static void adjusted(Arm *a, size_t slot, const Projection *field, size_t offset) {
    address(a, slot, field);
    if (offset) {
        immediate(a, 12, offset);
        inst(a, 0x8b0c0129);
    }
}
static void discriminant(Arm *a, Operand of) {
    const Record *r = of.type.record;
    const EnumTag tag = r->tag;
    adjusted(a, of.slot, of.field, tag.offset);
    inst(a, 0x39400120U | size_code(tag.width));
    if (tag.holder == SIZE_MAX) {
        return;
    }
    immediate(a, 1, tag.first);
    if (r->variant_count == 2) {
        inst(a, 0xeb01001f);
        inst(a, tag.holder == 0 ? 0x9a9f17e0U : 0x9a9f07e0U);
        return;
    }
    // Clamp to the holder, then rotate back to declaration order as in variant_index.
    inst(a, 0xcb010000);
    immediate(a, 1, r->variant_count - 1);
    inst(a, 0xeb01001f);
    inst(a, 0x9a813000);
    immediate(a, 1, tag.holder + 1);
    inst(a, 0x8b010000);
    immediate(a, 1, r->variant_count);
    inst(a, 0xeb010002);
    inst(a, 0x9a802040);
}
static void store(Arm *a, const Instruction *i, size_t offset, size_t size) {
    if (i->dest != SIZE_MAX && size) {
        adjusted(a, i->dest, i->field, offset);
        inst(a, 0x39000120U | size_code(size));
    }
}
static void store_result(Arm *a, const Instruction *i) {
    store(a, i, 0, layout_of(written_type(i)).size);
}
static bool indirect(Type type) {
    return type.record || type.kind == ARRAY_TYPE || layout_of(type).size > 8;
}

// X9 holds the destination and X10 the source. No alignment is required.
static void copy_forward(Arm *a, size_t size) {
    assert(size);
    immediate(a, 12, size);
    inst(a, 0x3840154d);
    inst(a, 0x3800152d);
    inst(a, 0xf100058c);
    inst(a, 0x54ffffa1);
}
static void copy_bytes(Arm *a, size_t size) {
    if (!size) {
        return;
    }
    if (size == 1 || size == 2 || size == 4 || size == 8) {
        inst(a, 0x39400140U | size_code(size));
        inst(a, 0x39000120U | size_code(size));
        return;
    }
    copy_forward(a, size);
}
static void copy_value(Arm *a, const Instruction *i, size_t offset, Operand arg) {
    const size_t bytes = layout_of(arg.type).size;
    if (!bytes || i->dest == SIZE_MAX) {
        return;
    }
    if (indirect(arg.type)) {
        arm_operand_address(a, arg);
        inst(a, 0xaa0903ea);
        adjusted(a, i->dest, i->field, offset);
        copy_bytes(a, bytes);
    } else {
        arm_load(a, 0, arg);
        store(a, i, offset, bytes);
    }
}
static void length(Arm *a, Operand of) {
    if (of.type.kind == ARRAY_TYPE) {
        immediate(a, 0, of.type.count);
    } else if (of.field->kind == RANGE_PATH) {
        local_address(a, 9, of.field->end);
        inst(a, 0xf9400120);
        local_address(a, 9, of.field->start);
        inst(a, 0xf9400121);
        inst(a, 0xcb010000);
    } else {
        address(a, of.slot, of.field->parent);
        inst(a, 0xf9400520);
    }
}

static void argument_slot(Arm *a, size_t index, unsigned reg) {
    if (index < 4096) {
        inst(a, 0xf90003e0U | ((uint32_t)index << 10U) | reg);
    } else {
        immediate(a, 12, index * 8);
        inst(a, 0xf82c6be0U | reg);
    }
}
static void invoke(Arm *a, const Instruction *i) {
    const bool via = indirect(i->callee->result);
    const size_t count = i->arity + (via ? 1U : 0U);
    const size_t size = align_up(count * 8, 16);
    if (size) {
        immediate(a, 12, size);
        inst(a, 0xcb2c63ff);
    }
    if (via) {
        adjusted(a, i->dest, i->field, 0);
        argument_slot(a, 0, 9);
    }
    for (size_t k = 0; k < i->arity; k++) {
        Operand arg = i->args[k];
        if (!k && i->method_slot) {
            arg.type = primitive("usize");
        }
        if (indirect(arg.type)) {
            arm_operand_address(a, arg);
            argument_slot(a, k + (via ? 1U : 0U), 9);
        } else {
            arm_load(a, 0, arg);
            argument_slot(a, k + (via ? 1U : 0U), 0);
        }
    }
    if (i->method_slot) {
        arm_operand_address(a, i->args[0]);
        inst(a, 0xf940052a);
        immediate(a, 12, i->method_slot * 8);
        inst(a, 0xf86c694c);
        inst(a, 0x8b0c014c);
        inst(a, 0xd63f0180);
    } else {
        call(a, i->callee->index);
    }
    if (size) {
        immediate(a, 12, size);
        inst(a, 0x8b2c63ff);
    }
    if (!via) {
        store_result(a, i);
    }
    jump(a, i->target);
}
static void finish(Arm *a) {
    const Type type = a->function->result;
    if (indirect(type)) {
        local_address(a, 10, 0);
        inst(a, 0xf9400ba9);
        copy_bytes(a, layout_of(type).size);
    } else if (type.kind == UNIT) {
        immediate(a, 0, 0);
    } else {
        arm_load(a, 0, (Operand){.type = type, .slot = 0});
    }
    inst(a, 0x910003bf);
    inst(a, 0xa8c17bfd);
    inst(a, 0xd65f03c0);
}
static void emit(Arm *a, const Instruction *i) {
    switch (i->kind) {
    case LIVE:
    case DEAD:
    case DEINIT:
        break;
    case COPY:
    case CAST:
        copy_value(a, i, 0, i->left);
        break;
    case REPEAT_VALUE: {
        const size_t size = layout_of(i->left.type).size, total = layout_of(i->at->type).size;
        if (i->dest != SIZE_MAX && total) {
            copy_value(a, i, 0, i->left);
            if (total > size) {
                adjusted(a, i->dest, i->field, 0);
                inst(a, 0xaa0903ea);
                immediate(a, 12, size);
                inst(a, 0x8b0c0129);
                copy_forward(a, total - size);
            }
        }
        break;
    }
    case DYNAMIC_LAYOUT:
        arm_operand_address(a, i->left);
        inst(a, 0xf9400520);
        inst(a, 0xf9400000U | ((uint32_t)i->constant << 10U));
        store_result(a, i);
        break;
    case QUERY_LAYOUT:
        immediate(a, 0, layout_value(i));
        store_result(a, i);
        break;
    case OFFSET: {
        const Intrinsic op = i->at->value.callee->intrinsic;
        arm_load(a, 1, i->right);
        arm_load(a, 0, i->left);
        immediate(a, 2, layout_of(*i->left.type.element).size);
        if (op == PTR_DISTANCE) {
            inst(a, 0xcb010000);
            inst(a, 0x9ac20c00);
        } else {
            inst(a, op == PTR_ADD ? 0x9b020020U : 0x9b028020U);
        }
        store_result(a, i);
        break;
    }
    case LENGTH:
        length(a, i->left);
        store_result(a, i);
        break;
    case UPCAST_TYPE:
        arm_operand_address(a, i->left);
        inst(a, 0xf9400120);
        store(a, i, 0, 8);
        arm_operand_address(a, i->left);
        inst(a, 0xf940052a);
        immediate(a, 12, i->constant);
        inst(a, 0xf86c694c);
        inst(a, 0x8b0c0140);
        store(a, i, 8, 8);
        break;
    case ERASE_TYPE:
        if (i->at->kind == OWN) {
            arm_operand_address(a, i->left);
            inst(a, 0xaa0903e0);
        } else {
            arm_load(a, 0, i->left);
        }
        store(a, i, 0, 8);
        data_address(a, i->table->offset);
        inst(a, 0xaa0903e0);
        store(a, i, 8, 8);
        break;
    case TO_SLICE:
        arm_load(a, 0, i->left);
        store(a, i, 0, 8);
        immediate(a, 0, i->left.type.element->count);
        store(a, i, 8, 8);
        break;
    case ADDRESS:
        if (unsized(i->left.type)) {
            length(a, i->left);
            store(a, i, 8, 8);
        }
        if (i->left.slot == SIZE_MAX) {
            data_address(a, i->constant);
        } else {
            address(a, i->left.slot, i->left.field);
        }
        inst(a, 0xaa0903e0);
        store(a, i, 0, 8);
        break;
    case ASSEMBLE:
        if (i->at->kind == VARIANT) {
            const Record *r = i->at->type.record;
            uint64_t tag = 0;
            if (tag_bits(r, i->at->value.variant->index, &tag)) {
                immediate(a, 0, tag);
                store(a, i, r->tag.offset, r->tag.width);
            }
        }
        for (size_t k = 0; k < input_count(i); ++k) {
            copy_value(a, i, field_offset(i->at->type, field_start(i->at) + k), i->args[k]);
        }
        break;
    case DISCRIMINANT: {
        discriminant(a, i->left);
        store_result(a, i);
        break;
    }
    case CALCULATE:
        arm_calculate(a, i);
        store_result(a, i);
        break;
    case INTRINSIC:
        arm_intrinsic(a, i);
        store_result(a, i);
        break;
    case INVOKE:
        invoke(a, i);
        break;
    case DESTROY:
    case GOTO:
        jump(a, i->target);
        break;
    case SWITCH:
        arm_load(a, 0, i->left);
        immediate(a, 1,
                  negative(i->left.type, i->case_value) ? i->case_value | ~mask_of(i->left.type)
                                                        : i->case_value);
        inst(a, 0xeb01001f);
        inst(a, 0x54000041);
        jump(a, i->target);
        jump(a, i->other);
        break;
    case ASSERT_VALUE:
        arm_load(a, 0, i->left);
        inst(a, 0xf100001f);
        arm_trap(a, i, EQ, i->trap);
        jump(a, i->target);
        break;
    case RET:
        finish(a);
        break;
    }
}

static void prologue(Arm *a, const Function *f) {
    inst(a, 0xa9bf7bfd);
    inst(a, 0x910003fd);
    if (f->mir->frame_size) {
        immediate(a, 12, f->mir->frame_size);
        inst(a, 0xcb2c63ff);
    }
    const size_t first = indirect(f->result) ? 3 : 2;
    for (size_t j = 0; j < f->arity; j++) {
        const Type type = f->params[j].type;
        const unsigned reg = indirect(type) || (!j && f->enclosing && !reference(type)) ? 10 : 0;
        if (j + first < 4096) {
            inst(a, 0xf94003a0U | ((uint32_t)(j + first) << 10U) | reg);
        } else {
            immediate(a, 12, (first + j) * 8);
            inst(a, 0xf86c6ba0U | reg);
        }
        local_address(a, 9, j + 1);
        const size_t bytes = layout_of(type).size;
        if (reg) {
            copy_bytes(a, bytes);
        } else if (bytes) {
            inst(a, 0x39000120U | size_code(bytes));
        }
    }
}

bool arm_code(Arm *a, const Checked *checked, const bool *reachable) {
    Buffer *image = a->code;
    assert(image->length % 4 == 0);
    a->entries = NEW(image->arena, size_t, checked->count);
    call(a, checked->entry->index);
    service(a, 0);
    for (const Function *f = checked->functions; f; f = f->next) {
        if (!reachable[f->index]) {
            continue;
        }
        a->function = f;
        a->entries[f->index] = image->length;
        a->blocks = NEW(image->arena, size_t, f->mir->block_count);
        prologue(a, f);
        for (const BasicBlock *block = f->mir->blocks; block; block = block->next) {
            a->blocks[block->id] = image->length;
            for (const Instruction *i = block->first; i; i = i->next) {
                emit(a, i);
            }
            if (image->length > INT32_MAX) {
                return false;
            }
        }
    }
    return true;
}
