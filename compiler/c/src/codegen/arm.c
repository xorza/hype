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
bool arm_finish(const Arm *a) {
    Buffer *out = a->code;
    for (const ArmFix *f = a->fixes; f; f = f->next) {
        const size_t to = (f->base ? *f->base : 0) + f->offset;
        if (f->kind == ADDRESS_FIX) {
            const size_t from = f->at + (f->base == &a->data ? code_delta(a->values) : 0);
            const size_t delta = to / 4096 - from / 4096;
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
    patch_tables(out, a->values, a->data, a->entries);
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
        immediate(a, 8, index == 0 ? 94 : 64);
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
    if (a->panic_lock && trap != FINISH_PANIC) {
        call(a, a->panic_lock->index);
    }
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
    fix(a, (ArmFix){.base = &a->data,
                    .offset = data_offset(a->values, offset),
                    .kind = ADDRESS_FIX,
                    .reg = 9});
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
        inst(a, op | ((type.bits - 1U) << 10U) | (reg << 5U) | reg);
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
    const Record *r = record_of(of.type);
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
    return record_if_any(type) || type.kind == ARRAY_TYPE || layout_of(type).size > 8;
}

// X9 holds the destination and X10 the source, which are read again as they are written where the
// one begins inside the other. No alignment is required.
static void repeat_forward(Arm *a, size_t size) {
    assert(size);
    immediate(a, 12, size);
    inst(a, 0x3840154d);
    inst(a, 0x3800152d);
    inst(a, 0xf100058c);
    inst(a, 0x54ffffa1);
}
static void copy_bytes(Arm *a, size_t size) {
    // X9 holds the destination and X10 the source, and the bytes go through X13 and X14.
    enum { PAIR = 16, STRAIGHT = 64 };
    size_t left = size;
    if (size > STRAIGHT) {
        immediate(a, 12, size / PAIR);
        inst(a, 0xa8c1394d);
        inst(a, 0xa881392d);
        inst(a, 0xf100058c);
        inst(a, 0x54ffffa1);
        left = size % PAIR;
    }
    uint32_t offset = 0;
    for (; left - offset >= PAIR; offset += PAIR) {
        inst(a, 0xa940394dU | offset / 8 << 15U);
        inst(a, 0xa900392dU | offset / 8 << 15U);
    }
    for (uint32_t part = 8; part; part /= 2) {
        if (left - offset >= part) {
            inst(a, 0x3940014dU | size_code(part) | offset / part << 10U);
            inst(a, 0x3900012dU | size_code(part) | offset / part << 10U);
            offset += part;
        }
    }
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
        immediate(a, 0, array_length(of.type));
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

typedef struct {
    unsigned integers, floats;
    size_t stack;
} MacArgs;
typedef struct {
    enum { INTEGER_ARG, FLOAT_ARG, STACK_ARG } kind;
    unsigned reg;
    size_t offset, size;
} MacLocation;
// Touches each page and the new end, so that no step is over the page that guards the stack's end.
static void reserve_stack(Arm *a, size_t reserve) {
    if (reserve >= 4096) {
        immediate(a, 12, reserve / 4096);
        inst(a, 0xd14007ff);
        inst(a, 0xf90003ff);
        inst(a, 0xf100058c);
        inst(a, 0x54ffffa1);
        reserve %= 4096;
    }
    if (reserve) {
        inst(a, 0xd10003ffU | ((uint32_t)reserve << 10U));
        inst(a, 0xf90003ff);
    }
}
static MacLocation mac_location(MacArgs *args, const Instruction *i, size_t index) {
    const Type type = i->args[index].type;
    const bool variadic = index >= i->data.call->callee->arity;
    if (!variadic) {
        if (type.kind == FLOAT && args->floats < 8) {
            return (MacLocation){.kind = FLOAT_ARG, .reg = args->floats++};
        }
        if (type.kind != FLOAT && args->integers < 8) {
            return (MacLocation){.kind = INTEGER_ARG, .reg = args->integers++};
        }
    }
    // Darwin packs fixed stack arguments at their own width. Each variadic argument gets a word.
    const size_t size = variadic ? 8 : layout_of(type).size;
    const size_t offset = align_up(args->stack, size);
    args->stack = offset + size;
    return (MacLocation){.kind = STACK_ARG, .offset = offset, .size = size};
}
static void external_call(Arm *a, const Instruction *i) {
    MacArgs args = {0};
    for (size_t k = 0; k < i->data.call->arity; k++) {
        (void)mac_location(&args, i, k);
    }
    const size_t size = align_up(args.stack, 16);
    reserve_stack(a, size);
    args = (MacArgs){0};
    for (size_t k = 0; k < i->data.call->arity; k++) {
        const Operand arg = i->args[k];
        const MacLocation at = mac_location(&args, i, k);
        switch (at.kind) {
        case INTEGER_ARG:
            arm_load(a, at.reg, arg);
            break;
        case FLOAT_ARG:
            arm_load(a, 10, arg);
            inst(a, (arg.type.bits == 32 ? 0x1e270140U : 0x9e670140U) | at.reg);
            break;
        case STACK_ARG:
            arm_load(a, 10, arg);
            immediate(a, 12, at.offset);
            inst(a, 0x382c6beaU | size_code(at.size));
            break;
        }
    }
    call(a, i->data.call->callee->index);
    if (size) {
        immediate(a, 12, size);
        inst(a, 0x8b2c63ff);
    }
    if (i->data.call->callee->result.kind == FLOAT) {
        inst(a, i->data.call->callee->result.bits == 32 ? 0x1e260000U : 0x9e660000U);
    }
    store_result(a, i);
    jump(a, i->target);
}
static void invoke(Arm *a, const Instruction *i) {
    if (!i->data.call->method_slot && external_function(i->data.call->callee)) {
        external_call(a, i);
        return;
    }
    const bool via = indirect(i->data.call->callee->result);
    const size_t count = i->data.call->arity + (via ? 1U : 0U);
    const size_t size = align_up(count * 8, 16);
    reserve_stack(a, size);
    if (via) {
        adjusted(a, i->dest, i->field, 0);
        argument_slot(a, 0, 9);
    }
    for (size_t k = 0; k < i->data.call->arity; k++) {
        Operand arg = i->args[k];
        if (!k && i->data.call->method_slot) {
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
    if (i->data.call->method_slot) {
        arm_operand_address(a, i->args[0]);
        inst(a, 0xf940052a);
        immediate(a, 12, i->data.call->method_slot * 8);
        inst(a, 0xf86c694c);
        inst(a, 0x8b0c014c);
        inst(a, 0xd63f0180);
    } else {
        call(a, i->data.call->callee->index);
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
    case MAKE_SLICE:
        copy_value(a, i, 0, i->args[0]);
        copy_value(a, i, 8, i->args[1]);
        break;
    case COPY:
    case CAST:
        copy_value(a, i, 0, i->args[0]);
        break;
    case REPEAT_VALUE: {
        const size_t size = layout_of(i->args[0].type).size, total = layout_of(i->at->type).size;
        if (i->dest != SIZE_MAX && total) {
            copy_value(a, i, 0, i->args[0]);
            if (total > size) {
                adjusted(a, i->dest, i->field, 0);
                inst(a, 0xaa0903ea);
                immediate(a, 12, size);
                inst(a, 0x8b0c0129);
                repeat_forward(a, total - size);
            }
        }
        break;
    }
    case DYNAMIC_LAYOUT: {
        const LayoutQuery query = value_layout(i);
        if (query.kind == FIXED_LAYOUT) {
            immediate(a, 0, query.bytes);
        } else {
            arm_operand_address(a, i->args[0]);
            inst(a, 0xf9400520);
            if (query.kind == TABLE_LAYOUT) {
                inst(a, 0xf9400000U | ((uint32_t)i->data.constant << 10U));
            } else if (query.bytes != 1) {
                immediate(a, 1, query.bytes);
                inst(a, 0x9b017c00);
            }
        }
        store_result(a, i);
        break;
    }
    case QUERY_LAYOUT:
        immediate(a, 0, layout_value(i));
        store_result(a, i);
        break;
    case OFFSET: {
        const Intrinsic op = i->at->value.callee->intrinsic;
        arm_load(a, 1, i->args[1]);
        arm_load(a, 0, i->args[0]);
        immediate(a, 2, layout_of(*element_of(i->args[0].type)).size);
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
        length(a, i->args[0]);
        store_result(a, i);
        break;
    case UPCAST_TYPE:
        arm_operand_address(a, i->args[0]);
        inst(a, 0xf9400120);
        store(a, i, 0, 8);
        arm_operand_address(a, i->args[0]);
        inst(a, 0xf940052a);
        immediate(a, 12, i->data.constant);
        inst(a, 0xf86c694c);
        inst(a, 0x8b0c0140);
        store(a, i, 8, 8);
        break;
    case ERASE_TYPE:
        if (i->at->kind == OWN) {
            arm_operand_address(a, i->args[0]);
            inst(a, 0xaa0903e0);
        } else {
            arm_load(a, 0, i->args[0]);
        }
        store(a, i, 0, 8);
        data_address(a, i->data.table->offset);
        inst(a, 0xaa0903e0);
        store(a, i, 8, 8);
        break;
    case TO_SLICE:
        arm_load(a, 0, i->args[0]);
        store(a, i, 0, 8);
        immediate(a, 0, array_length(*element_of(i->args[0].type)));
        store(a, i, 8, 8);
        break;
    case ADDRESS:
        if (unsized(i->args[0].type)) {
            length(a, i->args[0]);
            store(a, i, 8, 8);
        }
        if (i->args[0].slot == SIZE_MAX) {
            data_address(a, i->data.constant);
        } else {
            address(a, i->args[0].slot, i->args[0].field);
        }
        inst(a, 0xaa0903e0);
        store(a, i, 0, 8);
        break;
    case ASSEMBLE:
        if (i->at->kind == VARIANT) {
            const Record *r = record_of(i->at->type);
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
        discriminant(a, i->args[0]);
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
    case SWITCH: {
        arm_load(a, 0, i->args[0]);
        const SwitchCase first_arm = first_case(i);
        for (const SwitchCase *arm = &first_arm; arm; arm = arm->next) {
            immediate(a, 1,
                      negative(i->args[0].type, arm->value) ? arm->value | ~mask_of(i->args[0].type)
                                                            : arm->value);
            inst(a, 0xeb01001f);
            inst(a, 0x54000041);
            jump(a, arm->target);
        }
        jump(a, i->data.branch->other);
        break;
    }
    case ASSERT_VALUE:
        arm_load(a, 0, i->args[0]);
        inst(a, 0xf100001f);
        arm_trap(a, i, EQ, i->data.trap);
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
    reserve_stack(a, f->mir->frame_size);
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

static void state_address(Arm *a, unsigned reg, size_t offset) {
    fix(a, (ArmFix){.base = &a->state, .offset = offset, .kind = ADDRESS_FIX, .reg = reg});
}
static void heap_call(Arm *a, const Function *f, const Function *runtime) {
    const size_t hidden = indirect(f->result) ? 1U : 0U;
    const size_t count = f->arity + hidden;
    const size_t size = align_up((count + 1) * 8, 16);
    inst(a, 0xa9bf7bfd);
    inst(a, 0x910003fd);
    reserve_stack(a, size);
    if (hidden) {
        inst(a, 0xf9400baa);
        argument_slot(a, 0, 10);
    }
    state_address(a, 9, HEAP_OFFSET);
    argument_slot(a, hidden, 9);
    for (size_t i = hidden; i < count; i++) {
        inst(a, 0xf94003aaU | ((uint32_t)(i + 2) << 10U));
        argument_slot(a, i + 1, 10);
    }
    call(a, runtime->index);
    inst(a, 0x910003bf);
    inst(a, 0xa8c17bfd);
    inst(a, 0xd65f03c0);
}
static void linux_syscall(Arm *a, const Function *runtime) {
    inst(a, 0xf94003e8);
    inst(a, 0xa94087e0);
    inst(a, 0xa9418fe2);
    inst(a, 0xa94297e4);
    inst(a, 0xd4000001);
    if (runtime) {
        inst(a, 0xb4000040);
    }
    inst(a, 0xd65f03c0);
    if (runtime) {
        // The child already has its argument at the top of its own stack.
        inst(a, 0xaa1f03fd);
        call(a, runtime->index);
        immediate(a, 0, 0);
        immediate(a, 8, 93);
        inst(a, 0xd4000001);
        inst(a, 0xd4200000);
    }
}
static void arm_atomic(Arm *a, Intrinsic op) {
    if (op == ATOMIC_LOAD) {
        inst(a, 0xf94003e9);
        inst(a, 0xc8dffd20);
        return;
    }
    inst(a, 0xa94007e9);
    if (op == ATOMIC_STORE) {
        inst(a, 0xc89ffd21);
        return;
    }
    if (op == ATOMIC_SWAP) {
        inst(a, 0xc85ffd20);
        inst(a, 0xc803fd21);
        inst(a, 0x35ffffc3);
        return;
    }
    // On a mismatch clear the reservation. A lost reservation retries the load.
    inst(a, 0xf9400be2);
    inst(a, 0xc85ffd20);
    inst(a, 0xeb01001f);
    inst(a, 0x54000081);
    inst(a, 0xc803fd22);
    inst(a, 0x35ffff83);
    inst(a, 0xd65f03c0);
    inst(a, 0xd5033f5f);
}
static bool primitive_body(Arm *a, const Checked *checked, const Function *f) {
    const Function *runtime = runtime_function(checked, f->intrinsic);
    switch (f->intrinsic) {
    case NO_INTRINSIC:
        if (!a->external) {
            abort();
        }
        fix(a, (ArmFix){.base = &a->imports,
                        .offset = a->external[f->index] * 8,
                        .kind = ADDRESS_FIX,
                        .reg = 16});
        inst(a, 0xf9400210);
        inst(a, 0xd61f0200);
        return true;
    case THREAD_ENTRY:
        inst(a, 0x10000040);
        inst(a, 0xd65f03c0);
        inst(a, 0xa9bf7bfd);
        inst(a, 0x910003fd);
        inst(a, 0xf81f0fe0);
        call(a, runtime->index);
        immediate(a, 0, 0);
        inst(a, 0x910003bf);
        inst(a, 0xa8c17bfd);
        break;
    case CLONE:
    case CLONE_CHILD:
    case SYSCALL:
        linux_syscall(a, runtime);
        return true;
    case ATOMIC_LOAD:
    case ATOMIC_STORE:
    case ATOMIC_SWAP:
    case ATOMIC_COMPARE_SWAP:
        arm_atomic(a, f->intrinsic);
        break;
    case RANDOM_WORD:
        immediate(a, 0, RANDOM_BITS);
        break;
    case SIGNAL_RETURN:
    case FAULT_ENTRY:
        immediate(a, 0, 0);
        break;
    case START_DATA:
        state_address(a, 0, 0);
        break;
    case HEAP_ALLOC:
    case HEAP_FREE:
        heap_call(a, f, runtime);
        return true;
    case COPY_BYTES:
    case LOCK:
    case UNLOCK:
    case PANIC_TEXT:
    case START_THREAD:
        fix(a, (ArmFix){.base = &a->entries[runtime->index], .kind = JUMP_FIX});
        return true;
    default:
        write_string(&checked->program->diagnostics, "error: no native implementation for `");
        write_string(&checked->program->diagnostics, f->name);
        write_string(&checked->program->diagnostics, "`\n");
        return false;
    }
    inst(a, 0xd65f03c0);
    return true;
}
static void startup(Arm *a, const Checked *checked) {
    if (a->os == OS_LINUX) {
        inst(a, 0xf94003e0);
        inst(a, 0x910023e1);
        inst(a, 0x8b000c22);
        inst(a, 0x91002042);
    }
    state_address(a, 9, 0);
    inst(a, 0xb9000120);
    inst(a, 0xa9008921);
    const Function *start = language_function(checked, LI_RUNTIME_START);
    if (start) {
        call(a, start->index);
    }
    call(a, checked->entry->index);
    service(a, 0);
}
bool arm_code(Arm *a, const Checked *checked, const bool *reachable) {
    Buffer *image = a->code;
    assert(image->length % 4 == 0);
    a->entries = NEW(image->arena, size_t, checked->count);
    a->panic_lock = language_function(checked, LI_RUNTIME_PANIC_LOCK);
    startup(a, checked);
    for (const Function *f = checked->functions; f; f = f->next) {
        if (!reachable[f->index]) {
            continue;
        }
        a->function = f;
        a->entries[f->index] = image->length;
        if (!f->mir) {
            if (!primitive_body(a, checked, f)) {
                return false;
            }
            continue;
        }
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
    if (a->os == OS_LINUX) {
        a->state = align_up(image->length, SEGMENT_ALIGN);
    }
    return true;
}
