#include "x86.h"
#include "abi.h"
#include "base/arena.h"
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
#include "sema/types/type.h"
#include "sema/value/integer.h"
#include "source/text.h"
#include "syntax/node.h"
#include "target/platform.h"
#include "x86_ops.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

// A number of an instruction, which most of them extend by its sign.
void imm32(Buffer *out, uint64_t value) {
    if (value > INT32_MAX) {
        abort();
    }
    little(out, value, 4);
}
size_t displacement(Buffer *out) {
    const size_t at = out->length;
    little(out, 0, 4);
    return at;
}
void set_displacement(Buffer *out, size_t at, size_t to) {
    patch(out, at, to - (at + 4), 4);
}
static void relative(Emitter *e, const size_t *to) {
    Fixup *fix = NEW(e->code->arena, Fixup, 1);
    *fix = (Fixup){.at = displacement(e->code), .destination = to, .next = e->fixups};
    e->fixups = fix;
}

static void panic_exit(Emitter *e, Text message) {
    Buffer *out = e->code;
    if (e->windows) {
        BYTES(out, "\x48\x83\xec\x30\xb9\xf4\xff\xff\xff\xff\x15");
        relative(e, &e->sites.imports[STD_HANDLE]);
        BYTES(out, "\x48\x89\xc1\x48\x8d\x15");
    } else {
        BYTES(out, "\xb8\x01\0\0\0\xbf\x02\0\0\0\x48\x8d\x35");
    }
    const size_t address = displacement(out);
    if (e->windows) {
        BYTES(out, "\x41\xb8");
    } else {
        BYTES(out, "\xba");
    }
    const size_t length = displacement(out);
    if (e->windows) {
        BYTES(out, "\x4c\x8d\x4c\x24\x28\x48\xc7\x44\x24\x20\0\0\0\0\xff\x15");
        relative(e, &e->sites.imports[WRITE_FILE]);
        BYTES(out, "\xb9\x65\0\0\0\xff\x15");
        relative(e, &e->sites.imports[EXIT_PROCESS]);
    } else {
        BYTES(out, "\x0f\x05\xbf\x65\0\0\0\xb8\xe7\0\0\0\x0f\x05\x0f\x0b");
    }
    const size_t start = out->length;
    append(out, message);
    set_displacement(out, address, start);
    patch(out, length, out->length - start, 4);
}
void x86_trap(Emitter *e, const Instruction *i, unsigned condition, Trap trap) {
    Buffer *out = e->code;
    if (e->is_asked) {
        // R8B accumulates the conjunction of the conversion's checks.
        BYTES(out, "\x0f");
        little(out, (condition ^ 1U) + 0x10U, 1);
        BYTES(out, "\xc2\x41\x20\xd0");
        return;
    }
    BYTES(out, "\x0f");
    little(out, condition ^ 1U, 1);
    const size_t skip = displacement(out);
    if (e->panic_lock && trap != FINISH_PANIC) {
        BYTES(out, "\xe8");
        relative(e, &e->entries[e->panic_lock->index]);
    }
    e->message.length = 0;
    trap_text(&e->message, e->function, i->at, trap);
    panic_exit(e, (Text){.data = e->message.data, .length = e->message.length});
    set_displacement(out, skip, out->length);
}

enum { RAX = 0, RCX = 1, RSP = 4, RBP = 5, RSI = 6, RDI = 7, R10 = 10, R11 = 11 };
// An opcode of one byte, or of two after 0x0f, with what goes before it.
static const unsigned wide = 0x10000, after_66 = 0x20000, after_f3 = 0x40000;
static const unsigned mov_in = 0x8b, mov_out = 0x89;
// Memory as an instruction names it, at a distance from what a register holds.
typedef struct Place {
    unsigned base;
    size_t offset;
} Place;

static void constant64(Buffer *out, unsigned reg, uint64_t value) {
    little(out, 0x48U | reg / 8, 1);
    little(out, 0xb8U | reg % 8, 1);
    little(out, value, 8);
}
// Changes R10 where the distance is more than an instruction holds.
static void access(Buffer *out, unsigned op, unsigned reg, Place at) {
    const bool is_far = at.offset + (UINT64_C(1) << 31U) > UINT32_MAX;
    if (is_far) {
        assert(reg != R10);
        constant64(out, R10, at.offset);
    }
    if (op & after_66) {
        little(out, 0x66, 1);
    }
    if (op & after_f3) {
        little(out, 0xf3, 1);
    }
    const unsigned rex = (op & wide ? 8U : 0U) | (reg / 8 * 4) | (is_far ? 2U : 0U) | (at.base / 8);
    if (rex) {
        little(out, 0x40U | rex, 1);
    }
    if (op & 0xff00U) {
        little(out, 0x0f, 1);
    }
    little(out, op & 0xffU, 1);
    if (is_far) {
        // [base + r10], and RBP has no form without a distance.
        const unsigned after_base = at.base == RBP ? 0x44U : 4U;
        little(out, after_base | (reg % 8 * 8), 1);
        little(out, 0x10U | (at.base % 8), 1);
        little(out, 0, at.base == RBP ? 1 : 0);
        return;
    }
    const size_t width = !at.offset && at.base != RBP ? 0U : at.offset + 128 < 256 ? 1U : 4U;
    const unsigned mode = width == 4 ? 2U : (unsigned)width;
    little(out, (mode << 6U) | (reg % 8 * 8) | (at.base % 8), 1);
    if (at.base == RSP) {
        little(out, 0x24, 1);
    }
    little(out, at.offset, width);
}
static void take_address(Buffer *out, unsigned reg, Place at) {
    if (at.base != reg || at.offset) {
        access(out, wide | 0x8dU, reg, at);
    }
}
static Place after(Place at, size_t offset) {
    at.offset += offset;
    return at;
}
static Place on_stack(size_t offset) {
    return (Place){.base = RSP, .offset = offset};
}
static Place slot_place(const Emitter *e, size_t slot) {
    const Mir *mir = e->function->mir;
    return (Place){.base = RBP, .offset = mir->offsets[slot] - mir->frame_size};
}
// Changes R10 and R11 alone, and the place holds until the next one is asked for. The value travels
// in RAX.
static Place place(const Emitter *e, size_t slot, const Projection *field) {
    Buffer *out = e->code;
    size_t offset = 0;
    while (field && (field->kind == FIELD_PATH || field->kind == BYTE_PATH)) {
        offset += member_offset(field);
        field = field->parent;
    }
    if (!field) {
        return after(slot_place(e, slot), offset);
    }
    const Place from = place(e, slot, field->parent);
    if (field->kind == DEREF_PATH) {
        access(out, wide | mov_in, R11, from);
    } else {
        const size_t stride = stride_of(field);
        take_address(out, R11, from);
        if (stride > INT32_MAX) {
            constant64(out, R10, stride);
            access(out, wide | 0x0fafU, R10, slot_place(e, field->step.range.start));
        } else {
            access(out, wide | 0x69U, R10, slot_place(e, field->step.range.start));
            imm32(out, stride);
        }
        BYTES(out, "\x4d\x01\xd3");
    }
    return (Place){.base = R11, .offset = offset};
}

void x86_normalize(Buffer *out, Type type) {
    const unsigned shift = 64 - type.bits;
    if (!shift) {
        return;
    }
    BYTES(out, "\x48\xc1\xe0");
    little(out, shift, 1);
    BYTES(out, "\x48\xc1");
    little(out, type.kind == SIGNED ? 0xf8U : 0xe8U, 1);
    little(out, shift, 1);
}

static void load_memory(Buffer *out, Place at, size_t width) {
    switch (width) {
    case 0:
        BYTES(out, "\x31\xc0");
        return;
    case 1:
        access(out, 0x0fb6, RAX, at);
        break;
    case 2:
        access(out, 0x0fb7, RAX, at);
        break;
    case 4:
        access(out, mov_in, RAX, at);
        break;
    case 8:
        access(out, wide | mov_in, RAX, at);
        break;
    default:
        abort();
    }
}
void x86_load(const Emitter *e, Operand value) {
    Buffer *out = e->code;
    if (value.slot == SIZE_MAX) {
        BYTES(out, "\x48\xb8");
        little(out, stored_bits(value.type, value.value), 8);
        return;
    }
    load_memory(out, place(e, value.slot, value.field), layout_of(value.type).size);
    if (value.type.kind == SIGNED || value.type.kind == UNSIGNED) {
        x86_normalize(out, value.type);
    }
}
static void discriminant(const Emitter *e, Operand value) {
    const Record *r = record_of(value.type);
    const EnumTag tag = r->tag;
    Buffer *out = e->code;
    load_memory(out, after(place(e, value.slot, value.field), tag.offset), tag.width);
    if (tag.holder == SIZE_MAX) {
        return;
    }
    BYTES(out, "\x48\xb9");
    little(out, tag.first, 8);
    if (r->variant_count == 2) {
        BYTES(out, "\x48\x39\xc8");
        if (tag.holder == 0) {
            BYTES(out, "\x0f\x94\xc0");
        } else {
            BYTES(out, "\x0f\x95\xc0");
        }
        BYTES(out, "\x0f\xb6\xc0");
        return;
    }
    // Clamp to the holder, then rotate back to declaration order as in variant_index.
    BYTES(out, "\x48\x29\xc8\xb9");
    imm32(out, r->variant_count - 1);
    BYTES(out, "\x48\x39\xc8\x48\x0f\x43\xc1\xb9");
    imm32(out, tag.holder + 1);
    BYTES(out, "\x48\x01\xc8\xb9");
    imm32(out, r->variant_count);
    BYTES(out, "\x48\x89\xc2\x48\x29\xca\x48\x0f\x43\xc2");
}
static void store(const Emitter *e, size_t slot, const Projection *field, size_t offset,
                  size_t bytes) {
    if (!bytes || slot == SIZE_MAX) {
        return;
    }
    const Place at = after(place(e, slot, field), offset);
    switch (bytes) {
    case 1:
        access(e->code, 0x88, RAX, at);
        break;
    case 2:
        access(e->code, after_66 | mov_out, RAX, at);
        break;
    case 4:
        access(e->code, mov_out, RAX, at);
        break;
    case 8:
        access(e->code, wide | mov_out, RAX, at);
        break;
    default:
        abort();
    }
}
static void store_result(const Emitter *e, const Instruction *i) {
    store(e, i->dest, i->field, 0, layout_of(i->type).size);
}

static void jump(Emitter *e, const BasicBlock *block) {
    BYTES(e->code, "\xe9");
    relative(e, &e->blocks[block->id]);
}
// Takes back a jump to `block` that would be right before it.
static void begin_block(Emitter *e, const BasicBlock *block) {
    size_t *start = &e->blocks[block->id];
    const Fixup *last = e->fixups;
    if (last && last->destination == start && last->at + 4 == e->code->length) {
        e->code->length -= 5;
        e->fixups = last->next;
    }
    *start = e->code->length;
}
static void forward_copy(Buffer *out, size_t bytes) {
    if (bytes > INT32_MAX) {
        constant64(out, RCX, bytes);
    } else {
        BYTES(out, "\xb9");
        imm32(out, bytes);
    }
    BYTES(out, "\xf3\xa4");
}
// Forward, so that a part is read before a later one is written. By words, as a load of 16 bytes
// waits for two stores of eight, which is how most of them were written. Changes RAX, RCX, RSI and
// RDI.
static void copy_bytes(Buffer *out, Place from, Place to, size_t bytes) {
    if (bytes > 64) {
        take_address(out, RSI, from);
        take_address(out, RDI, to);
        forward_copy(out, bytes);
        return;
    }
    for (size_t offset = 0; offset < bytes;) {
        const Place source = after(from, offset), target = after(to, offset);
        const size_t left = bytes - offset;
        if (left >= 8) {
            access(out, wide | mov_in, RAX, source);
            access(out, wide | mov_out, RAX, target);
            offset += 8;
        } else if (left >= 4) {
            access(out, mov_in, RAX, source);
            access(out, mov_out, RAX, target);
            offset += 4;
        } else if (left >= 2) {
            access(out, after_66 | mov_in, RAX, source);
            access(out, after_66 | mov_out, RAX, target);
            offset += 2;
        } else {
            access(out, 0x8a, RAX, source);
            access(out, 0x88, RAX, target);
            offset += 1;
        }
    }
}
static Place data_place(const Emitter *e, size_t offset) {
    BYTES(e->code, "\x4c\x8d\x1d");
    set_displacement(e->code, displacement(e->code),
                     e->sites.data + data_offset(e->values, offset));
    return (Place){.base = R11};
}
static Place operand_place(const Emitter *e, Operand arg) {
    return arg.kind == TEXT_OPERAND ? data_place(e, arg.value) : place(e, arg.slot, arg.field);
}
static void copy_value(const Emitter *e, const Instruction *i, size_t offset, Operand arg) {
    const size_t size = layout_of(arg.type).size;
    if (!size) {
        return;
    }
    if (indirect(arg.type)) {
        Place from = operand_place(e, arg);
        if (from.base != RBP) {
            // The other place may need R11.
            take_address(e->code, RSI, from);
            from = (Place){.base = RSI};
        }
        copy_bytes(e->code, from, after(place(e, i->dest, i->field), offset), size);
    } else {
        x86_load(e, arg);
        store(e, i->dest, i->field, offset, size);
    }
}

static void sequence_length(const Emitter *e, Operand of) {
    Buffer *out = e->code;
    if (of.type.kind == ARRAY_TYPE) {
        BYTES(out, "\x48\xb8");
        little(out, array_length(of.type), 8);
    } else if (of.field->kind == RANGE_PATH) {
        access(out, wide | mov_in, RAX, slot_place(e, of.field->step.range.end));
        access(out, wide | 0x2bU, RAX, slot_place(e, of.field->step.range.start));
    } else {
        access(out, wide | mov_in, RAX, after(place(e, of.slot, of.field->parent), 8));
    }
}

// Touches each page and the new end, so that no step is over the page that guards the stack's end,
// and Windows grows the stack.
static void reserve_stack(const Emitter *e, size_t reserve) {
    if (!reserve) {
        return;
    }
    if (reserve >= 4096) {
        BYTES(e->code, "\x41\xbb");
        imm32(e->code, reserve / 4096);
        BYTES(e->code, "\x48\x81\xec\0\x10\0\0\x85\x04\x24\x41\xff\xcb\x75\xf1");
        reserve %= 4096;
    }
    if (reserve) {
        BYTES(e->code, "\x48\x81\xec");
        imm32(e->code, reserve);
        BYTES(e->code, "\x85\x04\x24");
    }
}

static Target x86_target(const Emitter *e) {
    return (Target){.arch = ARCH_X86_64, .os = e->windows ? OS_WINDOWS : OS_LINUX};
}
static void transfer_registers(const Emitter *e, const unsigned *integers, const CRegister *regs,
                               size_t count, Transfer direction) {
    const bool loads = direction == TO_REGISTERS;
    for (size_t j = 0; j < count; ++j) {
        const CRegister r = regs[j];
        if (r.kind == C_FLOAT) {
            access(e->code, loads ? after_f3 | 0x0f7eU : after_66 | 0x0fd6U, r.index,
                   on_stack(r.offset));
        } else {
            access(e->code, wide | (loads ? mov_in : mov_out), integers[r.index],
                   on_stack(r.offset));
        }
    }
}
static void c_inputs(const Emitter *e, const CCall *call, Transfer direction) {
    static const unsigned windows[] = {1, 2, 8, 9};
    static const unsigned system_v[] = {7, 6, 2, 1, 8, 9};
    transfer_registers(e, e->windows ? windows : system_v, call->inputs, call->input_count,
                       direction);
}
static void c_outputs(const Emitter *e, const CCall *call, Transfer direction) {
    static const unsigned result[] = {0, 2};
    transfer_registers(e, result, call->outputs, call->output_count, direction);
}
static void to_stack(Buffer *out, size_t offset) {
    access(out, wide | mov_out, RAX, on_stack(offset));
}
static void external_call(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    const Function *callee = i->data.call.callee;
    const bool by_pointer = i->data.call.kind == CALL_ADDRESS;
    const Operand *args = foreign_arguments(i);
    const CCall call = foreign_layout(out->arena, x86_target(e), i);
    const CArgument result = call.result;
    reserve_stack(e, call.frame_size);
    if (result.by_address) {
        take_address(out, RAX,
                     i->dest == SIZE_MAX ? on_stack(result.copy) : place(e, i->dest, i->field));
        to_stack(out, result.offset);
    }
    for (size_t j = 0; j < call.count; ++j) {
        const CArgument arg = call.args[j];
        if (!arg.size) {
            continue;
        }
        if (!indirect(args[j].type)) {
            x86_load(e, args[j]);
            to_stack(out, arg.offset);
            continue;
        }
        const Place to = on_stack(arg.by_address ? arg.copy : arg.offset);
        if (arg.by_address) {
            take_address(out, RAX, to);
            to_stack(out, arg.offset);
        }
        copy_bytes(out, operand_place(e, args[j]), to, arg.size);
    }
    if (by_pointer) {
        x86_load(e, i->args[0]);
        BYTES(out, "\x49\x89\xc3");
    }
    c_inputs(e, &call, TO_REGISTERS);
    if (!e->windows && callee->node && variadic_function(callee)) {
        BYTES(out, "\xb8");
        imm32(out, call.floats);
    }
    if (by_pointer) {
        BYTES(out, "\x41\xff\xd3");
    } else {
        BYTES(out, "\xe8");
        relative(e, &e->entries[callee->index]);
    }
    if (!result.by_address && i->dest != SIZE_MAX && result.size) {
        c_outputs(e, &call, FROM_REGISTERS);
        copy_bytes(out, on_stack(result.offset), place(e, i->dest, i->field), result.size);
    }
    if (call.frame_size) {
        BYTES(out, "\x48\x81\xc4");
        imm32(out, call.frame_size);
    }
    jump(e, i->target);
}

static void callback_parameters(const Emitter *e) {
    Buffer *out = e->code;
    const CCall *call = e->callback;
    if (e->windows) {
        // The caller owns the home space. Hype's copies may change RDI and RSI.
        BYTES(out, "\x48\x89\x7d\x10\x48\x89\x75\x18");
    }
    c_inputs(e, call, FROM_REGISTERS);
    for (size_t j = 0; j < call->count; ++j) {
        const CArgument arg = call->args[j];
        if (!arg.size) {
            continue;
        }
        Place from = arg.in_registers ? on_stack(arg.offset)
                                      : (Place){.base = RBP, .offset = arg.offset + 16};
        if (arg.by_address) {
            access(out, wide | mov_in, RSI, from);
            from = (Place){.base = RSI};
        }
        copy_bytes(out, from, slot_place(e, j + 1), arg.size);
    }
}
static void callback_result(const Emitter *e) {
    Buffer *out = e->code;
    const CArgument result = e->callback->result;
    const Type type = e->function->result;
    if (result.size && fills_register(type)) {
        x86_load(e, (Operand){.type = type, .slot = 0});
    } else if (result.size) {
        Place to = on_stack(result.offset);
        if (result.by_address) {
            access(out, wide | mov_in, RDI, to);
            to = (Place){.base = RDI};
        }
        copy_bytes(out, slot_place(e, 0), to, result.size);
        c_outputs(e, e->callback, TO_REGISTERS);
    }
    if (e->windows) {
        BYTES(out, "\x48\x8b\x7d\x10\x48\x8b\x75\x18");
    }
}
static void prologue(Buffer *out) {
    BYTES(out, "\x55\x48\x89\xe5");
}
static void epilogue(Emitter *e) {
    if (e->windows) {
        // Windows recognizes only a restricted instruction sequence while unwinding.
        BYTES(e->code, "\x48\x8d\x65\0\x5d\xc3");
    } else {
        BYTES(e->code, "\xc9\xc3");
    }
}
static void frame(Emitter *e, size_t start, size_t info) {
    WindowsImage *api = e->windows;
    api->frames[api->frame_count++] =
        (WindowsFrame){.start = start, .end = e->code->length, .info = info};
}
static const size_t *import_slot(const Emitter *e, const Function *f) {
    return &e->sites.imports[import_index(e->imports, f)];
}
static void emit(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    switch (i->kind) {
    case LIVE:
    case DEAD:
    case DEINIT:
        break;
    case DISCRIMINANT: {
        discriminant(e, i->args[0]);
        store_result(e, i);
        break;
    }
    case MAKE_SLICE:
        copy_value(e, i, 0, i->args[0]);
        copy_value(e, i, 8, i->args[1]);
        break;
    case CAST:
    case COPY:
        if (i->dest != SIZE_MAX) {
            copy_value(e, i, 0, i->args[0]);
        }
        break;
    case REPEAT_VALUE: {
        const size_t size = layout_of(i->args[0].type).size, total = layout_of(i->type).size;
        if (i->dest != SIZE_MAX && total) {
            copy_value(e, i, 0, i->args[0]);
            if (total > size) {
                const Place first = place(e, i->dest, i->field);
                take_address(out, RSI, first);
                take_address(out, RDI, after(first, size));
                // The source grows as each byte of the previous element reaches its destination.
                forward_copy(out, total - size);
            }
        }
        break;
    }
    case DYNAMIC_LAYOUT: {
        const LayoutQuery query = value_layout(i);
        if (query.kind == FIXED_LAYOUT) {
            BYTES(out, "\x48\xb8");
            little(out, query.bytes, 8);
        } else {
            access(out, wide | mov_in, RAX, after(operand_place(e, i->args[0]), 8));
            if (query.kind == TABLE_LAYOUT) {
                BYTES(out, "\x48\x8b\x40");
                little(out, i->data.measured.word * 8, 1);
            } else if (query.bytes != 1) {
                BYTES(out, "\x48\xb9");
                little(out, query.bytes, 8);
                BYTES(out, "\x48\x0f\xaf\xc1");
            }
        }
        store_result(e, i);
        break;
    }
    case FUNCTION_REF:
        if (external_function(i->data.function)) {
            BYTES(out, "\x48\x8b\x05");
            relative(e, import_slot(e, i->data.function));
        } else {
            BYTES(out, "\x48\x8d\x05");
            relative(e, &e->entries[i->data.function->index]);
        }
        store_result(e, i);
        break;
    case QUERY_LAYOUT:
        x86_load(e,
                 (Operand){.type = primitive("usize"), .slot = SIZE_MAX, .value = layout_value(i)});
        store_result(e, i);
        break;
    case OFFSET: {
        const Intrinsic op = i->data.step;
        x86_load(e, i->args[1]);
        BYTES(out, "\x48\x89\xc1");
        x86_load(e, i->args[0]);
        BYTES(out, "\x48\xba");
        little(out, layout_of(*element_of(i->args[0].type)).size, 8);
        if (op == PTR_DISTANCE) {
            BYTES(out, "\x48\x29\xc8\x48\x89\xd1\x48\x99\x48\xf7\xf9");
        } else {
            BYTES(out, "\x48\x0f\xaf\xca");
            if (op == PTR_ADD) {
                BYTES(out, "\x48\x01\xc8");
            } else {
                BYTES(out, "\x48\x29\xc8");
            }
        }
        store_result(e, i);
        break;
    }
    case LENGTH:
        sequence_length(e, i->args[0]);
        store_result(e, i);
        break;
    case UPCAST_TYPE:
        access(out, wide | mov_in, RAX, operand_place(e, i->args[0]));
        store(e, i->dest, i->field, 0, 8);
        access(out, wide | mov_in, RAX, after(operand_place(e, i->args[0]), 8));
        BYTES(out, "\x48\x03\x80");
        imm32(out, i->data.link);
        store(e, i->dest, i->field, 8, 8);
        break;
    case ERASE_TYPE:
        if (i->data.erased.owned) {
            take_address(out, RAX, operand_place(e, i->args[0]));
        } else {
            x86_load(e, i->args[0]);
        }
        store(e, i->dest, i->field, 0, 8);
        take_address(out, RAX, data_place(e, i->data.erased.table->offset));
        store(e, i->dest, i->field, 8, 8);
        break;
    case TO_SLICE:
        x86_load(e, i->args[0]);
        store(e, i->dest, i->field, 0, 8);
        BYTES(out, "\x48\xb8");
        little(out, array_length(*element_of(i->args[0].type)), 8);
        store(e, i->dest, i->field, 8, 8);
        break;
    case ADDRESS:
        if (unsized(i->args[0].type)) {
            sequence_length(e, i->args[0]);
            store(e, i->dest, i->field, 8, 8);
        }
        take_address(out, RAX,
                     i->args[0].slot == SIZE_MAX ? data_place(e, i->data.address.start)
                                                 : place(e, i->args[0].slot, i->args[0].field));
        store(e, i->dest, i->field, 0, 8);
        break;
    case ASSEMBLE: {
        if (i->data.variant) {
            const Record *r = record_of(i->type);
            uint64_t tag = 0;
            if (tag_bits(r, i->data.variant->index, &tag)) {
                x86_load(e, (Operand){.type = primitive("u64"), .slot = SIZE_MAX, .value = tag});
                store(e, i->dest, i->field, r->tag.offset, r->tag.width);
            }
        }
        for (size_t j = 0; j < i->arg_count; j++) {
            copy_value(e, i, field_offset(i->type, first_member(i) + j), i->args[j]);
        }
        break;
    }
    case CALCULATE:
        if (reference(i->args[0].type) && element_of(i->args[0].type)->kind == STR_TYPE) {
            const Place left = operand_place(e, i->args[0]);
            access(out, wide | mov_in, RSI, left);
            access(out, wide | mov_in, RCX, after(left, 8));
            const Place right = operand_place(e, i->args[1]);
            access(out, wide | mov_in, RDI, right);
            access(out, wide | 0x3bU, RCX, after(right, 8));
            BYTES(out, "\x75\x02\xf3\xa6\x0f");
            little(out, i->data.op == V_EQ ? 0x94U : 0x95U, 1);
            BYTES(out, "\xc0\x0f\xb6\xc0");
        } else {
            x86_calculate(e, i);
        }
        store_result(e, i);
        break;
    case INTRINSIC:
        x86_intrinsic(e, i);
        store_result(e, i);
        break;
    case INVOKE: {
        if (foreign_call(i)) {
            external_call(e, i);
            break;
        }
        const bool by_address = indirect(i->data.call.callee->result);
        size_t pushed = (i->arg_count + (by_address ? 1U : 0U)) % 2;
        if (pushed) {
            BYTES(out, "\x50");
        }
        for (size_t a = i->arg_count; a; a--) {
            Operand arg = i->args[a - 1];
            if (a == 1 && call_by_table(i)) {
                arg.type = primitive("usize");
            }
            if (indirect(arg.type)) {
                take_address(out, RAX, operand_place(e, arg));
            } else {
                x86_load(e, arg);
            }
            BYTES(out, "\x50");
            ++pushed;
        }
        if (by_address) {
            take_address(out, RAX, place(e, i->dest, i->field));
            BYTES(out, "\x50");
            ++pushed;
        }
        if (call_by_table(i)) {
            access(out, wide | mov_in, RAX, after(operand_place(e, i->args[0]), 8));
            BYTES(out, "\x48\x03\x80");
            imm32(out, i->data.call.method_slot * 8);
            BYTES(out, "\xff\xd0");
        } else {
            BYTES(out, "\xe8");
            relative(e, &e->entries[i->data.call.callee->index]);
        }
        if (pushed) {
            BYTES(out, "\x48\x81\xc4");
            imm32(out, pushed * 8);
        }
        if (!by_address) {
            store_result(e, i);
        }
        jump(e, i->target);
        break;
    }
    case DESTROY:
    case GOTO:
        jump(e, i->target);
        break;
    case ASSERT_VALUE:
        x86_load(e, i->args[0]);
        BYTES(out, "\x48\x85\xc0");
        x86_trap(e, i, 0x84, i->data.trap);
        jump(e, i->target);
        break;
    case SWITCH: {
        x86_load(e, i->args[0]);
        const Switch *branch = &i->data.branch;
        for (const SwitchCase *arm = branch->cases; arm < branch->cases + branch->count; ++arm) {
            if (arm->value) {
                BYTES(out, "\x48\xb9");
                little(out,
                       negative(i->args[0].type, arm->value)
                           ? arm->value | ~mask_of(i->args[0].type)
                           : arm->value,
                       8);
                BYTES(out, "\x48\x39\xc8");
            } else {
                BYTES(out, "\x48\x85\xc0");
            }
            BYTES(out, "\x0f\x84");
            relative(e, &e->blocks[arm->target->id]);
        }
        jump(e, branch->other);
        break;
    }
    case RET:
        if (e->callback) {
            callback_result(e);
        } else if (indirect(e->function->result)) {
            access(out, wide | mov_in, RDI, (Place){.base = RBP, .offset = 16});
            copy_bytes(out, slot_place(e, 0), (Place){.base = RDI},
                       layout_of(e->function->result).size);
        } else if (e->function->result.kind == UNIT) {
            BYTES(out, "\x31\xc0");
        } else {
            x86_load(e, (Operand){.type = e->function->result, .slot = 0});
        }
        epilogue(e);
        break;
    }
}

static void state_address(Emitter *e) {
    BYTES(e->code, "\x48\x8d\x05");
    relative(e, &e->sites.state);
}
static void heap_call(Emitter *e, const Function *f, const Function *runtime) {
    Buffer *out = e->code;
    const size_t hidden = indirect(f->result) ? 1U : 0U;
    const size_t passed = hidden + f->arity;
    prologue(out);
    BYTES(out, "\x4c\x8d\x5d\x08");
    if (passed % 2 == 0) {
        BYTES(out, "\x50");
    }
    for (size_t i = passed; i > hidden; --i) {
        BYTES(out, "\x41\xff\x73");
        little(out, i * 8, 1);
    }
    state_address(e);
    BYTES(out, "\x48\x83\xc0");
    little(out, HEAP_OFFSET, 1);
    BYTES(out, "\x50");
    if (hidden) {
        BYTES(out, "\x41\xff\x73\x08");
    }
    BYTES(out, "\xe8");
    relative(e, &e->entries[runtime->index]);
    epilogue(e);
    if (e->windows) {
        frame(e, e->entries[f->index], e->windows->frame_info);
    }
}
static bool primitive_body(Emitter *e, const Checked *checked, const Function *f) {
    Buffer *out = e->code;
    const Function *runtime = runtime_function(checked, f->intrinsic);
    switch (f->intrinsic) {
    case NO_INTRINSIC:
        if (f->node->kind == N_EXTERN_LET) {
            BYTES(out, "\x48\x8b\x05");
            relative(e, import_slot(e, f));
            BYTES(out, "\xc3");
        } else {
            BYTES(out, "\xff\x25");
            relative(e, import_slot(e, f));
        }
        break;
    case THREAD_ENTRY: {
        if (!e->windows) {
            BYTES(out, "\x48\x8d\x05\x01\0\0\0\xc3\x57\xe8");
            relative(e, &e->entries[runtime->index]);
            BYTES(out, "\x31\xc0\x48\x83\xc4\x08\xc3");
            break;
        }
        // The Windows start routine receives its argument in RCX and preserves RDI and RSI.
        BYTES(out, "\x48\x8d\x05\x01\0\0\0\xc3");
        const size_t callback = out->length;
        BYTES(out, "\x56\x57\x51\xe8");
        relative(e, &e->entries[runtime->index]);
        BYTES(out, "\x31\xc0\x48\x83\xc4\x08\x5f\x5e\xc3");
        frame(e, callback, e->windows->thread_info);
        break;
    }
    case CLONE:
    case CLONE_CHILD:
    case SYSCALL:
        // Linux enters the kernel with the fourth argument in R10: syscall overwrites RCX.
        BYTES(out, "\x48\x8b\x44\x24\x08\x48\x8b\x7c\x24\x10\x48\x8b\x74\x24\x18"
                   "\x48\x8b\x54\x24\x20\x4c\x8b\x54\x24\x28\x4c\x8b\x44\x24\x30"
                   "\x4c\x8b\x4c\x24\x38\x0f\x05");
        if (f->intrinsic == SYSCALL) {
            BYTES(out, "\xc3");
        } else {
            // Only the parent has a return address. The child's stack already holds the
            // runtime's sole argument, and the child exits without ending any other thread.
            BYTES(out, "\x48\x85\xc0\x74\x01\xc3\x31\xed\xe8");
            relative(e, &e->entries[runtime->index]);
            BYTES(out, "\x31\xff\xb8\x3c\0\0\0\x0f\x05\x0f\x0b");
        }
        break;
    case ATOMIC_LOAD:
        BYTES(out, "\x48\x8b\x44\x24\x08\x48\x8b\x00\xc3");
        break;
    case ATOMIC_STORE:
    case ATOMIC_SWAP:
        BYTES(out, "\x48\x8b\x54\x24\x08\x48\x8b\x44\x24\x10\x48\x87\x02\xc3");
        break;
    case ATOMIC_COMPARE_SWAP:
        BYTES(out, "\x48\x8b\x54\x24\x08\x48\x8b\x44\x24\x10\x48\x8b\x4c\x24\x18"
                   "\xf0\x48\x0f\xb1\x0a\xc3");
        break;
    case SIGNAL_RETURN:
        BYTES(out, "\x48\x8d\x05\x01\0\0\0\xc3\xb8\x0f\0\0\0\x0f\x05\x0f\x0b");
        break;
    case FAULT_ENTRY: {
        BYTES(out, "\x48\x8d\x05\x01\0\0\0\xc3");
        const size_t handler = out->length;
        prologue(out);
        if (e->windows) {
            // Only EXCEPTION_STACK_OVERFLOW is ours. All other exceptions continue the search.
            BYTES(out, "\x48\x8b\x01\x81\x38\xfd\0\0\xc0\x75\x07\x51\x51");
        } else {
            BYTES(out, "\x52\x56");
        }
        BYTES(out, "\xe8");
        relative(e, &e->entries[runtime->index]);
        if (e->windows) {
            BYTES(out, "\x31\xc0");
        }
        epilogue(e);
        if (e->windows) {
            frame(e, handler, e->windows->frame_info);
        }
        break;
    }
    case START_DATA:
        state_address(e);
        BYTES(out, "\xc3");
        break;
    case HEAP_ALLOC:
    case HEAP_FREE:
        heap_call(e, f, runtime);
        break;
    case RANDOM_WORD:
    case COPY_BYTES:
    case LOCK:
    case UNLOCK:
    case PANIC_TEXT:
    case START_THREAD:
        BYTES(out, "\xe9");
        relative(e, &e->entries[runtime->index]);
        break;
    default:
        write_string(&checked->program->diagnostics, "error: no native implementation for `");
        write_string(&checked->program->diagnostics, f->name);
        write_string(&checked->program->diagnostics, "`\n");
        return false;
    }
    return true;
}
// x86-64-v3, AES and PCLMULQDQ. Check OSXSAVE before XGETBV.
static void check_processor(Buffer *out) {
    BYTES(out, "\x31\xc0\x31\xc9\x0f\xa2\x83\xf8\x07\x72\x4a\xb8\x01\x00\x00\x00"
               "\x31\xc9\x0f\xa2\x81\xe1\x03\x32\xd8\x3a\x81\xf9\x03\x32\xd8\x3a"
               "\x75\x33\xb8\x07\x00\x00\x00\x31\xc9\x0f\xa2\x81\xe3\x28\x01\x00"
               "\x00\x81\xfb\x28\x01\x00\x00\x75\x1c\xb8\x01\x00\x00\x80\x31\xc9"
               "\x0f\xa2\x83\xe1\x21\x83\xf9\x21\x75\x0b\x31\xc9\x0f\x01\xd0\x83"
               "\xe0\x06\x83\xf8\x06");
}
// R8 is the RELR header. R9 holds the loader finalizer across both system calls.
static void move_data(Buffer *out) {
    BYTES(out, "\x4d\x89\xc2\x4d\x2b\x10\x49\x8b\x78\x08\x4c\x01\xd7\x49\x8b\x70"
               "\x10\xba\x03\x00\x00\x00\xb8\x0a\x00\x00\x00\x0f\x05\x48\x85\xc0"
               "\x75\x4d\x49\x8b\x48\x18\x49\x83\xc0\x20\x49\x8b\x10\x49\x83\xc0"
               "\x08\xf6\xc2\x01\x75\x0d\x49\x8d\x04\x12\x4c\x01\x10\x48\x83\xc0"
               "\x08\xeb\x18\x48\xd1\xea\xbb\x3f\x00\x00\x00\x48\xd1\xea\x73\x03"
               "\x4c\x01\x10\x48\x83\xc0\x08\xff\xcb\x75\xf0\x48\xff\xc9\x75\xca"
               "\xba\x01\x00\x00\x00\xb8\x0a\x00\x00\x00\x0f\x05\x48\x85\xc0");
}
static void require_equal(Emitter *e, const char *message) {
    BYTES(e->code, "\x0f\x84");
    const size_t ok = displacement(e->code);
    panic_exit(e, (Text){.data = message, .length = strlen(message)});
    set_displacement(e->code, ok, e->code->length);
}
static void linux_entry(Emitter *e) {
    Buffer *out = e->code;
    if (e->sites.moved != UNPLACED) {
        BYTES(out, "\x4c\x8d\x05");
        set_displacement(out, displacement(out), e->sites.moved);
        move_data(out);
        require_equal(e, NOT_MOVED);
    }
    state_address(e);
    BYTES(out, "\x48\x8b\x0c\x24\x48\x89\x08\x48\x8d\x54\x24\x08\x48\x89\x50\x08"
               "\x48\x8d\x54\xca\x08\x48\x89\x50\x10");
    if (started_by_libc(x86_target(e), e->imports)) {
        BYTES(out, "\x48\x89\xce\x48\x8d\x54\x24\x08\x31\xc9\x45\x31\xc0\x48\x8d\x3d");
        const size_t main_at = displacement(out);
        BYTES(out, "\x50\x54\xff\x15");
        set_displacement(out, displacement(out), e->sites.imports[LIBC_START]);
        BYTES(out, "\x0f\x0b");
        set_displacement(out, main_at, out->length);
        prologue(out);
    }
}
bool x86_code(Emitter *e, const Checked *checked, const bool *reachable) {
    Buffer *image = e->code;
    const size_t start_code = image->length;
    e->message.arena = image->arena;
    e->entries = unplaced(image->arena, checked->count);
    e->panic_lock = language_function(checked, LI_RUNTIME_PANIC_LOCK);
    if (e->windows) {
        BYTES(image, "\x48\x83\xec\x28");
    } else {
        BYTES(image, "\x49\x89\xd1\x31\xed");
    }
    check_processor(image);
    require_equal(e, "this program needs an x86-64-v3 processor with AES: Intel since Haswell, AMD "
                     "since Excavator\n");
    if (!e->windows) {
        linux_entry(e);
    }
    const Function *startup = language_function(checked, LI_RUNTIME_START);
    if (startup) {
        BYTES(image, "\xe8");
        relative(e, &e->entries[startup->index]);
    }
    BYTES(image, "\xe8");
    relative(e, &e->entries[checked->entry->index]);
    if (e->windows) {
        BYTES(image, "\x89\xc1\xff\x15");
        relative(e, &e->sites.imports[EXIT_PROCESS]);
        frame(e, start_code, e->windows->entry_info);
    } else if (started_by_libc(x86_target(e), e->imports)) {
        epilogue(e);
    } else {
        BYTES(image, "\x89\xc7\xb8\xe7\0\0\0\x0f\x05\x0f\x0b");
    }
    for (const Function *f = checked->functions; f; f = f->next) {
        if (!reachable[f->index]) {
            continue;
        }
        if (!f->mir) {
            e->entries[f->index] = image->length;
            if (!primitive_body(e, checked, f)) {
                return false;
            }
            continue;
        }
        e->function = f;
        e->entries[f->index] = image->length;
        e->blocks = unplaced(image->arena, f->mir->block_count);
        prologue(image);
        CCall callback = {0};
        e->callback = NULL;
        if (c_function(f)) {
            callback = c_call(image->arena, x86_target(e), f, NULL, f->arity);
            e->callback = &callback;
            reserve_stack(e, f->mir->frame_size + callback.frame_size);
            callback_parameters(e);
        } else {
            reserve_stack(e, f->mir->frame_size);
            const size_t start = indirect(f->result) ? 24 : 16;
            for (size_t j = 0; j < f->arity; j++) {
                const Type type = f->params[j].type;
                const size_t size = layout_of(type).size;
                const Place given = {.base = RBP, .offset = start + j * 8};
                if (indirect(type) || (!j && f->enclosing && !reference(type))) {
                    access(image, wide | mov_in, RSI, given);
                    copy_bytes(image, (Place){.base = RSI}, slot_place(e, j + 1), size);
                } else {
                    access(image, wide | mov_in, RAX, given);
                    store(e, j + 1, NULL, 0, size);
                }
            }
        }
        for (const BasicBlock *block = f->mir->blocks; block; block = block->next) {
            begin_block(e, block);
            for (const Instruction *i = block->first; i; i = i->next) {
                emit(e, i);
            }
            if (image->length > INT32_MAX) {
                return false;
            }
        }
        e->callback = NULL;
        if (e->windows) {
            frame(e, e->entries[f->index], e->windows->frame_info);
        }
    }
    if (started_by_libc(x86_target(e), e->imports)) {
        linked_entries(checked, e->entries, reachable);
    }
    return true;
}
void x86_finish(const Emitter *e) {
    for (const Fixup *fix = e->fixups; fix; fix = fix->next) {
        set_displacement(e->code, fix->at, placed(*fix->destination));
    }
}
