#include "arm.h"
#include "abi.h"
#include "arm_ops.h"
#include "base/arena.h"
#include "code.h"
#include "data.h"
#include "image.h"
#include "imports.h"
#include "reach.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/value/integer.h"
#include "source/text.h"
#include "syntax/node.h"
#include "target/platform.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

struct ArmFix {
    size_t at;
    const size_t *base;
    size_t offset;
    enum { ADDRESS_FIX, JUMP_FIX, CALL_FIX } kind;
    unsigned reg;
    ArmFix *next;
};

void inst(Arm *a, uint32_t bits) {
    little(a->code.out, bits, 4);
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
    ArmFix *f = NEW(a->code.out->arena, ArmFix, 1);
    *f = item;
    f->at = a->code.out->length;
    f->next = a->fixes;
    a->fixes = f;
    inst(a, 0);
    if (f->kind == ADDRESS_FIX) {
        inst(a, 0);
    }
}
bool arm_finish(const Arm *a) {
    Buffer *out = a->code.out;
    for (const ArmFix *f = a->fixes; f; f = f->next) {
        const size_t to = (f->base ? placed(*f->base) : 0) + f->offset;
        if (f->kind == ADDRESS_FIX) {
            const size_t pages = to - to % 4096 - (f->at - f->at % 4096);
            if (pages + (UINT64_C(1) << 32U) >= UINT64_C(1) << 33U) {
                return false;
            }
            const size_t delta = pages / 4096;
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
    return true;
}

static void jump(Arm *a, const BasicBlock *block) {
    fix(a, (ArmFix){.base = &a->code.blocks[block->id], .kind = JUMP_FIX});
}
static void call(Arm *a, size_t index) {
    fix(a, (ArmFix){.base = &a->code.entries[index], .kind = CALL_FIX});
}

static void service(Arm *a, SystemCall call) {
    if (code_target(&a->code).os == OS_LINUX) {
        immediate(a, 8, call == SYSTEM_WRITE ? 64 : 94);
        inst(a, 0xd4000001);
    } else {
        fix(a, (ArmFix){.base = &a->code.sites.imports[call], .kind = ADDRESS_FIX, .reg = 16});
        inst(a, 0xf9400210);
        inst(a, 0xd63f0200);
    }
}

static void panic_exit(Arm *a, Text line) {
    Buffer *out = a->code.out;
    immediate(a, 0, 2);
    size_t *message = unplaced(out->arena, 1);
    fix(a, (ArmFix){.base = message, .kind = ADDRESS_FIX, .reg = 1});
    const size_t length = out->length;
    inst(a, 0);
    inst(a, 0);
    service(a, SYSTEM_WRITE);
    immediate(a, 0, 101);
    service(a, SYSTEM_EXIT_NOW);
    *message = out->length;
    append(out, line);
    const size_t size = out->length - *message;
    patch(out, length, 0xd2800002U | ((size & 0xffffU) << 5U), 4);
    patch(out, length + 4, 0xf2a00002U | ((size >> 16U) << 5U), 4);
    repeat(out, 0, align_up(out->length, 4) - out->length);
}
static void require_equal(Arm *a, const char *message) {
    const size_t at = a->code.out->length;
    inst(a, 0);
    panic_exit(a, (Text){.data = message, .length = strlen(message)});
    patch(a->code.out, at, 0x54000000U | ((a->code.out->length - at) << 3U), 4);
}

void arm_trap(Arm *a, const Instruction *i, Condition condition, Trap trap) {
    if (a->code.is_asked) {
        // csel w8, wzr, w8, condition clears the result on any failed check.
        inst(a, 0x1a8803e8U | ((unsigned)condition << 12U));
        return;
    }
    Buffer *out = a->code.out;
    const size_t at = out->length;
    inst(a, 0);
    const Function *lock = lock_before(&a->code, trap);
    if (lock) {
        call(a, lock->index);
    }
    panic_exit(a, panic_line(&a->code, i, trap));
    patch(out, at, 0x54000000U | ((out->length - at) << 3U) | ((unsigned)condition ^ 1U), 4);
}

static void local_address(Arm *a, unsigned reg, size_t slot) {
    const Mir *mir = a->code.function->mir;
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
    } else if (field->kind == FIELD_PATH || field->kind == BYTE_PATH) {
        const size_t offset = member_offset(field);
        if (offset) {
            immediate(a, 12, offset);
            inst(a, 0x8b0c0129);
        }
    } else {
        local_address(a, 11, field->step.range.start);
        inst(a, 0xf940016b);
        immediate(a, 12, stride_of(field));
        inst(a, 0x9b0c7d6b);
        inst(a, 0x8b0b0129);
    }
}

static void data_address(Arm *a, size_t offset) {
    fix(a, (ArmFix){.base = &a->code.sites.data,
                    .offset = data_offset(a->code.link->values, offset),
                    .kind = ADDRESS_FIX,
                    .reg = 9});
}
void arm_operand_address(Arm *a, Operand value) {
    if (value.kind == TEXT_OPERAND) {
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
    store(a, i, 0, layout_of(i->type).size);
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
        local_address(a, 9, of.field->step.range.end);
        inst(a, 0xf9400120);
        local_address(a, 9, of.field->step.range.start);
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
static void transfer_registers(Arm *a, const CRegister *regs, size_t count, Transfer direction) {
    for (size_t j = 0; j < count; ++j) {
        const CRegister r = regs[j];
        immediate(a, 12, r.offset);
        const uint32_t kind = r.kind == C_FLOAT ? size_code(r.width) | 0x04000000U : size_code(8);
        const uint32_t op = direction == TO_REGISTERS ? 0x386c6be0U : 0x382c6be0U;
        inst(a, op | kind | r.index);
    }
}
static void external_call(Arm *a, const Instruction *i) {
    const Function *callee = i->data.call.callee;
    const Operand *args = foreign_arguments(i);
    const CCall call_layout = foreign_layout(a->code.out->arena, code_target(&a->code), i);
    const CArgument result = call_layout.result;
    reserve_stack(a, call_layout.frame_size);
    if (result.by_address) {
        if (i->dest == SIZE_MAX) {
            immediate(a, 12, result.copy);
            inst(a, 0x8b2c63e9);
        } else {
            address(a, i->dest, i->field);
        }
        argument_slot(a, result.offset / 8, 9);
    }
    for (size_t j = 0; j < call_layout.count; ++j) {
        const CArgument arg = call_layout.args[j];
        if (!arg.size) {
            continue;
        }
        if (!indirect(args[j].type)) {
            arm_load(a, 10, args[j]);
            const size_t width = arg.in_registers ? 8 : arg.size;
            immediate(a, 12, arg.offset);
            inst(a, 0x382c6beaU | size_code(width));
            continue;
        }
        arm_operand_address(a, args[j]);
        inst(a, 0xaa0903ea);
        immediate(a, 12, arg.by_address ? arg.copy : arg.offset);
        inst(a, 0x8b2c63e9);
        if (arg.by_address) {
            argument_slot(a, arg.offset / 8, 9);
        }
        copy_bytes(a, arg.size);
    }
    transfer_registers(a, call_layout.inputs, call_layout.input_count, TO_REGISTERS);
    if (i->data.call.kind == CALL_ADDRESS) {
        arm_load(a, 16, i->args[0]);
        inst(a, 0xd63f0200);
    } else {
        call(a, callee->index);
    }
    if (!result.by_address && i->dest != SIZE_MAX && result.size) {
        transfer_registers(a, call_layout.outputs, call_layout.output_count, FROM_REGISTERS);
        immediate(a, 12, result.offset);
        inst(a, 0x8b2c63ea);
        address(a, i->dest, i->field);
        copy_bytes(a, result.size);
    }
    if (call_layout.frame_size) {
        immediate(a, 12, call_layout.frame_size);
        inst(a, 0x8b2c63ff);
    }
    jump(a, i->target);
}
static void callback_parameters(Arm *a) {
    const CCall *layout = a->code.callback;
    transfer_registers(a, layout->inputs, layout->input_count, FROM_REGISTERS);
    for (size_t j = 0; j < layout->count; ++j) {
        const CArgument arg = layout->args[j];
        if (!arg.size) {
            continue;
        }
        if (arg.in_registers) {
            immediate(a, 12, arg.offset);
            inst(a, 0x8b2c63ea);
        } else {
            immediate(a, 12, arg.offset + 16);
            inst(a, 0x8b0c03aa);
        }
        if (arg.by_address) {
            inst(a, 0xf940014a);
        }
        local_address(a, 9, j + 1);
        copy_bytes(a, arg.size);
    }
}
static void callback_result(Arm *a) {
    const CArgument result = a->code.callback->result;
    const Type type = a->code.function->result;
    if (!result.size) {
        return;
    }
    if (fills_register(type)) {
        arm_load(a, 0, (Operand){.type = type, .slot = 0});
        return;
    }
    local_address(a, 10, 0);
    immediate(a, 12, result.offset);
    inst(a, result.by_address ? 0xf86c6be9U : 0x8b2c63e9U);
    copy_bytes(a, result.size);
    transfer_registers(a, a->code.callback->outputs, a->code.callback->output_count, TO_REGISTERS);
}
static void invoke(Arm *a, const Instruction *i) {
    if (foreign_call(i)) {
        external_call(a, i);
        return;
    }
    const bool via = indirect(i->data.call.callee->result);
    const size_t count = i->arg_count + (via ? 1U : 0U);
    const size_t size = align_up(count * 8, 16);
    reserve_stack(a, size);
    if (via) {
        adjusted(a, i->dest, i->field, 0);
        argument_slot(a, 0, 9);
    }
    for (size_t k = 0; k < i->arg_count; k++) {
        const Operand arg = passed_argument(i, k);
        if (indirect(arg.type)) {
            arm_operand_address(a, arg);
            argument_slot(a, k + (via ? 1U : 0U), 9);
        } else {
            arm_load(a, 0, arg);
            argument_slot(a, k + (via ? 1U : 0U), 0);
        }
    }
    if (call_by_table(i)) {
        arm_operand_address(a, i->args[0]);
        inst(a, 0xf940052a);
        immediate(a, 12, i->data.call.method_slot * 8);
        inst(a, 0xf86c694c);
        inst(a, 0x8b0c014c);
        inst(a, 0xd63f0180);
    } else {
        call(a, i->data.call.callee->index);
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
    const Type type = a->code.function->result;
    if (a->code.callback) {
        callback_result(a);
    } else if (indirect(type)) {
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
    Instruction call;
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
        const size_t size = layout_of(i->args[0].type).size, total = layout_of(i->type).size;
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
                inst(a, 0xf9400000U | ((uint32_t)i->data.measured.word << 10U));
            } else if (query.bytes != 1) {
                immediate(a, 1, query.bytes);
                inst(a, 0x9b017c00);
            }
        }
        store_result(a, i);
        break;
    }
    case SHADER_REF:
        // `reachable_functions` refuses what names one.
        assert(false);
        break;
    case FUNCTION_REF:
        if (external_function(i->data.function)) {
            fix(a, (ArmFix){.kind = ADDRESS_FIX, .base = import_slot(&a->code, i->data.function)});
            inst(a, 0xf9400000);
        } else {
            fix(a,
                (ArmFix){.kind = ADDRESS_FIX, .base = &a->code.entries[i->data.function->index]});
        }
        store_result(a, i);
        break;
    case QUERY_LAYOUT:
        immediate(a, 0, layout_value(i));
        store_result(a, i);
        break;
    case OFFSET: {
        const Intrinsic op = i->data.step;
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
        immediate(a, 12, i->data.link);
        inst(a, 0xf86c694c);
        inst(a, 0x8b0c0140);
        store(a, i, 8, 8);
        break;
    case ERASE_TYPE:
        if (i->data.erased.owned) {
            arm_operand_address(a, i->args[0]);
            inst(a, 0xaa0903e0);
        } else {
            arm_load(a, 0, i->args[0]);
        }
        store(a, i, 0, 8);
        data_address(a, i->data.erased.table->offset);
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
            data_address(a, i->data.address.start);
        } else {
            address(a, i->args[0].slot, i->args[0].field);
        }
        inst(a, 0xaa0903e0);
        store(a, i, 0, 8);
        break;
    case ASSEMBLE:
        if (i->data.variant) {
            const Record *r = record_of(i->type);
            uint64_t tag = 0;
            if (tag_bits(r, i->data.variant->index, &tag)) {
                immediate(a, 0, tag);
                store(a, i, r->tag.offset, r->tag.width);
            }
        }
        for (size_t k = 0; k < i->arg_count; ++k) {
            copy_value(a, i, field_offset(i->type, first_member(i) + k), i->args[k]);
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
        const Switch *branch = &i->data.branch;
        for (const SwitchCase *arm = branch->cases; arm < branch->cases + branch->count; ++arm) {
            immediate(a, 1, stored_bits(i->args[0].type, arm->value));
            inst(a, 0xeb01001f);
            inst(a, 0x54000041);
            jump(a, arm->target);
        }
        jump(a, branch->other);
        break;
    }
    case ASSERT_VALUE:
        arm_load(a, 0, i->args[0]);
        inst(a, 0xf100001f);
        if (told_by_call(&a->code, i, &call)) {
            const size_t at = a->code.out->length;
            inst(a, 0);
            invoke(a, &call);
            patch(a->code.out, at, 0x54000001U | ((a->code.out->length - at) << 3U), 4);
        } else {
            arm_trap(a, i, EQ, i->data.trap);
        }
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
    if (a->code.callback) {
        reserve_stack(a, f->mir->frame_size + a->code.callback->frame_size);
        callback_parameters(a);
        return;
    }
    reserve_stack(a, f->mir->frame_size);
    const size_t first = indirect(f->result) ? 3 : 2;
    for (size_t j = 0; j < f->arity; j++) {
        const Type type = f->params[j].type;
        const unsigned reg = given_by_address(f, j) ? 10 : 0;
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
    fix(a,
        (ArmFix){.base = &a->code.sites.state, .offset = offset, .kind = ADDRESS_FIX, .reg = reg});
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
    // An `Option` is returned through the first word given, and given by its address.
    if (op == ATOMIC_LOAD_POINTER) {
        inst(a, 0xa94027ea);
        inst(a, 0xc8dffd20);
        inst(a, 0xf9000140);
        return;
    }
    inst(a, 0xa94007e9);
    if (op == ATOMIC_STORE_POINTER) {
        inst(a, 0xf9400021);
    }
    if (op == ATOMIC_STORE || op == ATOMIC_STORE_POINTER) {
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
// Writes the text that the first argument leads to, in a program where no package does.
static void write_text(Arm *a) {
    inst(a, 0xa9bf7bfd);
    inst(a, 0x910003fd);
    inst(a, 0xf9400be9);
    inst(a, 0xa9400921);
    immediate(a, 0, 2);
    service(a, SYSTEM_WRITE);
    inst(a, 0xa8c17bfd);
    inst(a, 0xd65f03c0);
}
static bool primitive_body(Arm *a, const Function *f) {
    const Function *runtime = runtime_function(a->code.link->checked, f->intrinsic);
    switch (f->intrinsic) {
    case NO_INTRINSIC:
        fix(a, (ArmFix){.base = import_slot(&a->code, f), .kind = ADDRESS_FIX, .reg = 16});
        if (f->node->kind == N_EXTERN_LET) {
            inst(a, 0xf9400200);
            inst(a, 0xd65f03c0);
        } else {
            inst(a, 0xf9400210);
            inst(a, 0xd61f0200);
        }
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
    case ATOMIC_LOAD_POINTER:
    case ATOMIC_STORE_POINTER:
    case ATOMIC_SWAP:
    case ATOMIC_COMPARE_SWAP:
        arm_atomic(a, f->intrinsic);
        break;
    case SIGNAL_RETURN:
        inst(a, 0x10000040);
        inst(a, 0xd65f03c0);
        immediate(a, 8, 139);
        inst(a, 0xd4000001);
        inst(a, 0xd4200000);
        return true;
    case FAULT_ENTRY:
        inst(a, 0x10000040);
        inst(a, 0xd65f03c0);
        inst(a, 0xa9bf7bfd);
        inst(a, 0x910003fd);
        inst(a, 0xa9bf0be1);
        call(a, runtime->index);
        inst(a, 0x910003bf);
        inst(a, 0xa8c17bfd);
        break;
    case START_DATA:
        state_address(a, 0, 0);
        break;
    case HEAP_ALLOC:
    case HEAP_FREE:
        heap_call(a, f, runtime);
        return true;
    case RANDOM_WORD:
    case COPY_BYTES:
    case LOCK:
    case UNLOCK:
    case PANIC_TEXT:
    case START_THREAD:
        if (!runtime) {
            assert(f->intrinsic == PANIC_TEXT);
            write_text(a);
            return true;
        }
        fix(a, (ArmFix){.base = &a->code.entries[runtime->index], .kind = JUMP_FIX});
        return true;
    default:
        tell_no_code(&a->code, f);
        return false;
    }
    inst(a, 0xd65f03c0);
    return true;
}
// AT_HWCAP requires AES, PMULL, atomics and scalar and vector FP16. Save AT_PAGESZ in X13.
static void check_processor(Arm *a) {
    inst(a, 0xf94003eb);
    inst(a, 0x910043ec);
    inst(a, 0x8b0b0d8c);
    inst(a, 0xf840858b);
    inst(a, 0xb5ffffeb);
    inst(a, 0xd280000d);
    inst(a, 0xd280000e);
    inst(a, 0xa8c13d8b);
    inst(a, 0xb40000cb);
    inst(a, 0xf100197f);
    inst(a, 0x9a8d01ed);
    inst(a, 0xf100417f);
    inst(a, 0x9a8e01ee);
    inst(a, 0x17fffffa);
    inst(a, 0xd280e30b);
    inst(a, 0x8a0b01ce);
    inst(a, 0xeb0e017f);
}
// X9 is the RELR header. AT_PAGESZ tells where its first protected page starts.
static void move_data(Arm *a) {
    inst(a, 0xb400050d);
    inst(a, 0xf940012a);
    inst(a, 0xcb0a012a);
    inst(a, 0xa940852e);
    inst(a, 0x8b0e014e);
    inst(a, 0x8b0e0021);
    inst(a, 0xcb0d03ed);
    inst(a, 0x8a0d01ce);
    inst(a, 0xcb0e0021);
    inst(a, 0xaa0e03e0);
    inst(a, 0xd2800062);
    inst(a, 0xd2801c48);
    inst(a, 0xd4000001);
    inst(a, 0xb5000320);
    inst(a, 0xf9400d2d);
    inst(a, 0x91008129);
    inst(a, 0xf840852f);
    inst(a, 0x370000cf);
    inst(a, 0x8b0f014b);
    inst(a, 0xf940016c);
    inst(a, 0x8b0a018c);
    inst(a, 0xf800856c);
    inst(a, 0x1400000a);
    inst(a, 0xd28007f0);
    inst(a, 0xd341fdef);
    inst(a, 0x3600008f);
    inst(a, 0xf940016c);
    inst(a, 0x8b0a018c);
    inst(a, 0xf900016c);
    inst(a, 0x9100216b);
    inst(a, 0xf1000610);
    inst(a, 0x54ffff21);
    inst(a, 0xf10005ad);
    inst(a, 0x54fffde1);
    inst(a, 0xaa0e03e0);
    inst(a, 0xd2800022);
    inst(a, 0xd2801c48);
    inst(a, 0xd4000001);
    inst(a, 0xf100001f);
    inst(a, 0x14000002);
    inst(a, 0xf10005bf);
}
static void linux_start(Arm *a) {
    if (started_by_libc(&a->code)) {
        inst(a, 0xaa0003e5);
    }
    check_processor(a);
    require_equal(a, "this program needs an ARMv8.1 processor that computes on 16-bit floats and "
                     "has AES, as the Neoverse N1\n");
    if (a->code.sites.moved != UNPLACED) {
        fix(a, (ArmFix){.base = &a->code.sites.moved, .kind = ADDRESS_FIX, .reg = 9});
        move_data(a);
        require_equal(a, NOT_MOVED);
    }
}
static void startup(Arm *a) {
    const Checked *checked = a->code.link->checked;
    if (code_target(&a->code).os == OS_LINUX) {
        inst(a, 0xf94003e0);
        inst(a, 0x910023e1);
        inst(a, 0x8b000c22);
        inst(a, 0x91002042);
    }
    state_address(a, 9, 0);
    inst(a, 0xb9000120);
    inst(a, 0xa9008921);
    if (started_by_libc(&a->code)) {
        inst(a, 0xaa0103e2);
        inst(a, 0xaa0003e1);
        immediate(a, 3, 0);
        immediate(a, 4, 0);
        inst(a, 0x910003e6);
        size_t *main_at = unplaced(a->code.out->arena, 1);
        fix(a, (ArmFix){.base = main_at, .kind = ADDRESS_FIX});
        fix(a,
            (ArmFix){.base = &a->code.sites.imports[LIBC_START], .kind = ADDRESS_FIX, .reg = 16});
        inst(a, 0xf9400210);
        inst(a, 0xd63f0200);
        inst(a, 0xd4200000);
        *main_at = a->code.out->length;
        inst(a, 0xa9bf7bfd);
        inst(a, 0x910003fd);
    }
    const Function *start = language_function(checked, LI_RUNTIME_START);
    if (start) {
        call(a, start->index);
    }
    call(a, checked->entry->index);
    if (started_by_libc(&a->code)) {
        inst(a, 0xa8c17bfd);
        inst(a, 0xd65f03c0);
    } else {
        service(a, SYSTEM_EXIT);
    }
}
bool arm_code(Arm *a) {
    const Buffer *image = a->code.out;
    assert(image->length % 4 == 0);
    if (code_target(&a->code).os == OS_LINUX) {
        linux_start(a);
    }
    startup(a);
    for (const Function *f = a->code.link->checked->functions; f; f = f->next) {
        if (!a->code.link->reachable[f->index]) {
            continue;
        }
        begin_function(&a->code, f);
        if (!f->mir) {
            if (!primitive_body(a, f)) {
                return false;
            }
            continue;
        }
        prologue(a, f);
        for (const BasicBlock *block = f->mir->blocks; block; block = block->next) {
            a->code.blocks[block->id] = image->length;
            for (const Instruction *i = block->first; i; i = i->next) {
                emit(a, i);
            }
            if (image->length > INT32_MAX) {
                return false;
            }
        }
    }
    end_functions(&a->code);
    return true;
}
