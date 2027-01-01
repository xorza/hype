#include "interpret.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "operands.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "sema/value/builtin.h"
#include "sema/value/float.h"
#include "sema/value/integer.h"
#include "source/text.h"
#include "storage.h"
#include "syntax/node.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static bool calculate(const Instruction *i, uint64_t a, uint64_t b, uint64_t *result) {
    const Type type = i->args[0].type;
    if (type.kind == FLOAT) {
        *result = float_op(i->data.op, type.bits, a, b);
        return true;
    }
    const uint64_t mask = mask_of(type);
    const bool neg_a = negative(type, a), neg_b = negative(type, b);
    const uint64_t x = neg_a ? (0 - a) & mask : a, y = neg_b ? (0 - b) & mask : b;
    const bool minus = neg_a != neg_b;
    const uint64_t limit = type.kind == SIGNED ? (mask >> 1U) + (minus ? 1U : 0U) : mask;
    const bool less = minus ? neg_a : a < b;
    uint64_t r = 0;
    switch (i->data.op) {
    case V_ADD:
    case V_SUB: {
        const bool add = i->data.op == V_ADD;
        r = (add ? a + b : a - b) & mask;
        if (type.kind == SIGNED) {
            if (add != minus && negative(type, r) != neg_a) {
                return false;
            }
        } else if (add ? b > mask - a : a < b) {
            return false;
        }
        break;
    }
    case V_NEG:
        r = (0 - a) & mask;
        if (a && a == r) {
            return false;
        }
        break;
    case V_NOT:
        r = ~a & mask;
        break;
    case V_MUL:
        if (y && x > limit / y) {
            return false;
        }
        r = (a * b) & mask;
        break;
    case V_DIV:
        if (!y || x / y > limit) {
            return false;
        }
        r = x / y;
        if (minus) {
            r = (0 - r) & mask;
        }
        break;
    case V_REM:
        if (!y) {
            return false;
        }
        r = x % y;
        if (neg_a) {
            r = (0 - r) & mask;
        }
        break;
    case V_SHL:
    case V_SHR:
        if (b >= type.bits || neg_b) {
            return false;
        }
        if (i->data.op == V_SHL) {
            r = (a << b) & mask;
        } else {
            r = neg_a ? mask ^ ((mask ^ a) >> b) : a >> b;
        }
        break;
    case V_BIT_AND:
        r = a & b;
        break;
    case V_BIT_OR:
        r = a | b;
        break;
    case V_BIT_XOR:
        r = a ^ b;
        break;
    case V_EQ:
        r = a == b;
        break;
    case V_NE:
        r = a != b;
        break;
    case V_LT:
        r = less;
        break;
    case V_LE:
        r = less || a == b;
        break;
    case V_GT:
        r = !less && a != b;
        break;
    case V_GE:
        r = !less;
        break;
    default:
        abort();
    }
    *result = r;
    return true;
}

static bool convert(Type from, Type to, uint64_t a, Builtin op, uint64_t *result) {
    if (from.kind == FLOAT || to.kind == FLOAT) {
        return convert_float(from, to, a, result);
    }
    const uint64_t mask = mask_of(to);
    const bool minus = negative(from, a);
    const uint64_t extended = minus ? a | ~mask_of(from) : a;
    *result = extended & mask;
    if (op == WRAPPING) {
        return true;
    }
    if (to.kind == CHARACTER) {
        return extended <= 0x10ffff && (extended < 0xd800 || extended > 0xdfff);
    }
    return negative(to, *result) == minus && (minus ? (*result | ~mask) : *result) == extended;
}
static bool intrinsic(const Mir *mir, const Instruction *i, const Stack *stack, uint64_t *result) {
    const Builtin op = i->data.builtin.op;
    const Type to = i->type, from = i->args[0].type;
    const uint64_t a = read_value(mir, stack, &i->args[0]);
    const uint64_t b = method_arity(op) ? read_value(mir, stack, &i->args[1]) : 0;
    const uint64_t mask = mask_of(to);
    switch (op) {
    case EXACT:
    case WRAPPING:
        return convert(from, to, a, op, result);
    case FITS: {
        uint64_t converted = 0;
        *result = convert(from, converted_to(i), a, op, &converted) ? 1U : 0U;
        return true;
    }
    case WRAP_ADD:
        *result = (a + b) & mask;
        break;
    case WRAP_SUB:
        *result = (a - b) & mask;
        break;
    case WRAP_MUL:
        *result = (a * b) & mask;
        break;
    case COUNT_ONES:
    case LEADING_ZEROS:
    case TRAILING_ZEROS: {
        unsigned count = 0;
        for (unsigned j = 0; j < from.bits; j++) {
            const unsigned shift = op == LEADING_ZEROS ? from.bits - 1 - j : j;
            const unsigned bit = (unsigned)((a >> shift) & 1U);
            if (op == COUNT_ONES) {
                count += bit;
            } else if (bit) {
                break;
            } else {
                count++;
            }
        }
        *result = count;
        break;
    }
    default:
        *result = float_method(op, from.bits, a, b,
                               op == MUL_ADD ? read_value(mir, stack, &i->args[2]) : 0);
        break;
    }
    return true;
}

enum {
    CALL_BYTES = 16,
    FRAME_COUNT = STACK_BYTES / CALL_BYTES,
    FRAMES_PER_PAGE = 256,
    SEGMENTS = 8
};
struct Machine {
    Frame *frames[FRAME_COUNT / FRAMES_PER_PAGE];
    Cells segments[SEGMENTS];
    Storage storage;
};
Storage *constant_storage(Machine *machine) {
    return &machine->storage;
}
static Frame *frame_at(const Machine *machine, size_t depth) {
    return &machine->frames[depth / FRAMES_PER_PAGE][depth % FRAMES_PER_PAGE];
}

// A loan into a live frame must survive stack growth. Each segment is twice as large
// as the one before it, up to one that can hold the whole logical stack.
static Frame *enter(Machine *machine, const Frame *caller, size_t depth, const Function *f) {
    const size_t used = caller ? caller->used + CALL_BYTES : 0;
    const size_t size = f->mir->frame_size;
    if (used > STACK_BYTES || size > STACK_BYTES - used) {
        return NULL;
    }
    Arena *arena = machine->storage.arena;
    const size_t page = depth / FRAMES_PER_PAGE;
    if (!machine->frames[page]) {
        machine->frames[page] = NEW(arena, Frame, FRAMES_PER_PAGE);
    }
    Frame *frame = frame_at(machine, depth);
    *frame = (Frame){.function = f, .used = used + size};
    if (caller && size <= caller->remaining) {
        frame->cells = cells_at(caller->cells, caller->function->mir->frame_size);
        frame->remaining = caller->remaining - size;
        frame->segment = caller->segment;
    } else {
        size_t segment = caller ? caller->segment + 1 : 0;
        assert(segment < SEGMENTS);
        size_t capacity = (size_t)STACK_BYTES >> (SEGMENTS - 1 - segment);
        while (capacity < size) {
            capacity *= 2;
            ++segment;
        }
        if (!machine->segments[segment].bytes) {
            machine->segments[segment] = new_cells(arena, capacity);
        }
        frame->cells = machine->segments[segment];
        frame->remaining = capacity - size;
        frame->segment = segment;
    }
    unset_cells(&machine->storage, frame->cells, size);
    return frame;
}
static Word argument_word(const Mir *mir, const Stack *stack, const Operand *arg) {
    const size_t width = layout_of(arg->type).size;
    if (width == 8) {
        return operand_word(mir, stack, arg);
    }
    if (width > 8) {
        storage_error(stack->storage, BAD_VALUE);
        return (Word){0};
    }
    return (Word){.bits = read_value(mir, stack, arg)};
}
static bool external_call(const Externals *externals, const Stack *stack, const Instruction *call,
                          const Function *f, Cells dest, Execution *result) {
    const size_t start = call->data.call.kind == CALL_ADDRESS ? 1U : 0U;
    const size_t count = call->arg_count - start;
    const Mir *mir = stack->frame->function->mir;
    Word args[16] = {0};
    Word returned = {0};
    result->status = NO_EXTERNAL;
    if (!externals || count > sizeof(args) / sizeof(*args)) {
        return false;
    }
    for (size_t j = 0; j < count; j++) {
        args[j] = argument_word(mir, stack, &call->args[start + j]);
        if (stack->storage->fault) {
            return false;
        }
    }
    if (f->intrinsic == SYSCALL) {
        result->syscall = args[0].bits;
    }
    const External external = {.function = f, .args = args, .arity = count};
    if (!externals->answer(externals->context, external, &returned)) {
        return false;
    }
    const size_t width = layout_of(f->result).size;
    if (dest.bytes && width) {
        if (width == 8) {
            put_word(dest, returned);
        } else {
            assert(width < 8);
            put_number(dest, width, returned.bits);
        }
    }
    return true;
}
static void synchronization(const Stack *stack, const Instruction *call, Cells dest) {
    Storage *s = stack->storage;
    const Mir *mir = stack->frame->function->mir;
    const Operand *args = call->args;
    const Intrinsic op = call->data.call.callee->intrinsic;
    const Word ptr = operand_word(mir, stack, &args[0]);
    const AccessMode mode = op == ATOMIC_LOAD ? OBSERVE : MODIFY;
    const Cells at = access_memory(s, ptr, laid_out(8, 8), mode);
    const uint64_t current = op == ATOMIC_STORE ? 0 : get_number(s, at, 8);
    if (s->fault) {
        return;
    }
    if (op == LOCK || op == UNLOCK) {
        if (op == LOCK && current) {
            storage_error(s, RELOCKED);
            return;
        }
        if (op == UNLOCK && !current) {
            storage_error(s, NOT_LOCKED);
            return;
        }
        put_number(at, 8, op == LOCK);
    } else if (op != ATOMIC_LOAD) {
        const uint64_t value = read_value(mir, stack, &args[1]);
        if (op != ATOMIC_COMPARE_SWAP) {
            put_number(at, 8, value);
        } else if (current == value) {
            put_number(at, 8, read_value(mir, stack, &args[2]));
        }
    }
    if (dest.bytes && (op == ATOMIC_LOAD || op == ATOMIC_SWAP || op == ATOMIC_COMPARE_SWAP)) {
        put_number(dest, 8, current);
    }
}
static void pointer_access(const Stack *stack, const Instruction *call, Cells dest) {
    Storage *s = stack->storage;
    const Mir *mir = stack->frame->function->mir;
    const Operand *args = call->args;
    const Word ptr = operand_word(mir, stack, &args[0]);
    if (call->data.call.callee->intrinsic == ATOMIC_LOAD_POINTER) {
        const Word found = get_word(s, access_memory(s, ptr, laid_out(8, 8), OBSERVE));
        if (!s->fault && dest.bytes) {
            put_word(dest, found);
        }
        return;
    }
    const Word value = operand_word(mir, stack, &args[1]);
    const Cells at = access_memory(s, ptr, laid_out(8, 8), MODIFY);
    if (!s->fault) {
        put_word(at, value);
    }
}
static bool primitive_call(const Externals *externals, const Stack *stack, const Instruction *call,
                           Cells dest, Execution *out) {
    Storage *s = stack->storage;
    const Mir *mir = stack->frame->function->mir;
    const Operand *args = call->args;
    const Intrinsic op = call->data.call.callee->intrinsic;
    switch (op) {
    case HEAP_ALLOC: {
        const size_t size = (size_t)read_value(mir, stack, &args[0]);
        const size_t alignment = (size_t)read_value(mir, stack, &args[1]);
        const Word allocated = allocate_heap(s, laid_out(size, alignment));
        if (dest.bytes) {
            put_word(dest, allocated);
        }
        break;
    }
    case HEAP_FREE: {
        const Word at = operand_word(mir, stack, &args[0]);
        const size_t size = (size_t)read_value(mir, stack, &args[1]);
        const size_t alignment = (size_t)read_value(mir, stack, &args[2]);
        release_heap(s, at, laid_out(size, alignment));
        break;
    }
    case COPY_BYTES: {
        const Word from = operand_word(mir, stack, &args[0]);
        const Word to = operand_word(mir, stack, &args[1]);
        const size_t length = (size_t)read_value(mir, stack, &args[2]);
        copy_memory(s, from, to, length);
        break;
    }
    case START_DATA:
        if (!externals) {
            storage_error(s, NO_POINTER);
        }
        if (dest.bytes) {
            put_word(dest, s->start);
        }
        break;
    case THREAD_ENTRY:
    case SIGNAL_RETURN:
    case FAULT_ENTRY:
        storage_error(s, NO_POINTER);
        return false;
    case START_THREAD:
        if (dest.bytes) {
            put_number(dest, 1, 0);
        }
        break;
    case RANDOM_WORD:
        if (dest.bytes) {
            put_number(dest, 8, RANDOM_BITS);
        }
        break;
    case PANIC_TEXT: {
        const Text text = text_value(mir, stack, &args[0]);
        if (s->fault) {
            return false;
        }
        // More than the heap has room for takes all the steps there are.
        if (text.length > HEAP_BYTES_MAX - out->message.length) {
            out->status = OUT_OF_STEPS;
            return false;
        }
        s->work += text.length;
        append(&out->message, text);
        break;
    }
    case ATOMIC_LOAD_POINTER:
    case ATOMIC_STORE_POINTER:
        pointer_access(stack, call, dest);
        break;
    case ATOMIC_LOAD:
    case ATOMIC_STORE:
    case ATOMIC_COMPARE_SWAP:
    case ATOMIC_SWAP:
    case LOCK:
    case UNLOCK:
        synchronization(stack, call, dest);
        break;
    default:
        return external_call(externals, stack, call, call->data.call.callee, dest, out);
    }
    return true;
}
static void offset_pointer(const Stack *stack, const Mir *mir, const Instruction *i, Cells dest) {
    const Intrinsic op = i->data.step;
    const Word left = operand_word(mir, stack, &i->args[0]);
    const size_t stride = layout_of(*element_of(i->args[0].type)).size;
    Word result = {0};
    if (op == PTR_DISTANCE) {
        const Word right = operand_word(mir, stack, &i->args[1]);
        result.bits = pointer_distance(stack->storage, left, right, stride);
    } else {
        const uint64_t right = read_value(mir, stack, &i->args[1]);
        result = move_pointer(stack->storage, left, stride, right, op);
    }
    if (dest.bytes) {
        put_word(dest, result);
    }
}
// The table at an address, which is one of the type `object`.
static const VTable *table_of(const Checked *checked, Storage *s, uint64_t address, Type object) {
    const VTable *table = table_at(checked, address);
    if (!table || s->fault) {
        storage_error(s, BAD_VALUE);
        return NULL;
    }
    object.threads = table->object.threads;
    if (!written_alike(table->object, object)) {
        storage_error(s, BAD_VALUE);
        return NULL;
    }
    return table;
}
static const VTable *dynamic_table(const Checked *checked, const Stack *stack, const Mir *mir,
                                   const Operand *obj) {
    const Cells at = place_cells(stack, mir, obj->slot, obj->field, laid_out(16, 8), OBSERVE);
    const uint64_t address = get_number(stack->storage, cells_at(at, 8), 8);
    const Type object =
        reference(obj->type) || pointer(obj->type) ? *element_of(obj->type) : obj->type;
    return table_of(checked, stack->storage, address, object);
}
static uint64_t table_word(const Checked *checked, const VTable *table, size_t index) {
    return read_bits((const unsigned char *)checked->constants.data + table->offset + index * 8, 8);
}
// The address of what the operand is, which is a whole value there: `second` is the word after the
// address of one whose type states no size.
static Word lent_address(const Checked *checked, const Stack *stack, const Mir *mir,
                         const Operand *of, uint64_t second) {
    Storage *s = stack->storage;
    const Word at = address_of(stack, mir, of);
    Layout layout = laid_out(0, 1);
    if (!unsized(of->type)) {
        layout = layout_of(of->type);
    } else if (of->type.kind == SLICE_TYPE || of->type.kind == STR_TYPE) {
        if (of->type.kind == SLICE_TYPE) {
            layout = layout_of(*element_of(of->type));
        } else {
            layout.size = 1;
        }
        if (layout.size && second > SIZE_MAX / layout.size) {
            storage_error(s, PAST_END);
            return (Word){0};
        }
        layout.size *= (size_t)second;
    } else {
        const VTable *table = table_of(checked, s, second, of->type);
        if (!table) {
            return (Word){0};
        }
        layout = laid_out((size_t)table_word(checked, table, TABLE_SIZE),
                          (size_t)table_word(checked, table, TABLE_ALIGNMENT));
    }
    (void)access_memory(s, at, layout, OBSERVE);
    return at;
}
static const Function *dynamic_callee(const Checked *checked, const Stack *stack, const Mir *mir,
                                      const Instruction *i) {
    const VTable *table = dynamic_table(checked, stack, mir, &i->args[0]);
    if (!table || i->data.call.method_slot >= table->count ||
        !table->methods[i->data.call.method_slot]) {
        storage_error(stack->storage, BAD_VALUE);
        return NULL;
    }
    return table->methods[i->data.call.method_slot];
}
static void pass_arguments(const Stack *stack, const Instruction *i, const Frame *callee) {
    const Function *function = callee->function;
    const Mir *mir = stack->frame->function->mir;
    Storage *s = stack->storage;
    const size_t start = i->data.call.kind == CALL_ADDRESS ? 1U : 0U;
    if (function->arity + start != i->arg_count) {
        storage_error(s, BAD_VALUE);
        return;
    }
    for (size_t a = 0; a < function->arity; a++) {
        const Operand *arg = &i->args[start + a];
        const Cells dest = cells_at(callee->cells, function->mir->offsets[a + 1]);
        if (!a && call_by_table(i)) {
            const Word ptr = operand_word(mir, stack, arg);
            if (function->enclosing && !reference(function->params[0].type)) {
                const Layout layout = layout_of(function->params[0].type);
                const Cells source = access_memory(s, ptr, layout, OBSERVE);
                if (s->fault) {
                    return;
                }
                transfer(s, dest, source, layout.size);
            } else {
                put_word(dest, ptr);
            }
            continue;
        }
        copy_value(dest, mir, stack, arg);
    }
}
// At compile time the diagnostic carries the location separately. The
// comparison helper itself calls panic_at, so look for the call from user code.
static void panic_source(const Checked *checked, const Machine *machine, size_t depth,
                         Execution *out) {
    const Item *panic = checked->lang.items[LI_PANIC_AT];
    const Item *comparison = checked->lang.items[LI_ASSERT_FAILED_AT];
    const Item *told = checked->lang.items[LI_COMPTIME_FAILED];
    while (depth) {
        const Frame *origin = frame_at(machine, --depth);
        const Instruction *call = origin->call;
        if (told && origin->function == told->value.function) {
            // The place of an error is where it leaves the value, and its text has none.
            assert(depth);
            origin = frame_at(machine, --depth);
            out->function = origin->function;
            out->at = origin->call;
            out->is_told = true;
            return;
        }
        const Function *called = call->data.call.callee;
        const bool is_told = (panic && called == panic->value.function) ||
                             (comparison && called == comparison->value.function);
        if (!is_told && !called->panics_at_caller) {
            continue;
        }
        // A function that is passed its caller's line passes that on.
        const Operand *line = &call->args[is_told ? 0 : call->arg_count - 1];
        if (line->kind != TEXT_OPERAND) {
            continue;
        }
        out->function = origin->function;
        out->at = call;
        const Text start = *line->source.text;
        // Formatting the message can itself panic after printing part of it.
        for (size_t end = out->message.length; end >= start.length && end; end--) {
            const char *last = out->message.data + end - start.length;
            if (same_text((Text){.data = last, .length = start.length}, start)) {
                out->message.length -= end;
                memmove(out->message.data, out->message.data + end, out->message.length);
                break;
            }
        }
        return;
    }
}
// Where what failed in a function marked `@panics_at_caller` is told: the call that is the first of
// none.
static void caller_source(const Machine *machine, size_t depth, Execution *out) {
    const Function *failed = out->function;
    while (failed->panics_at_caller && depth) {
        const Frame *caller = frame_at(machine, --depth);
        failed = out->function = caller->function;
        out->at = caller->call;
    }
}
static void execute(const Checked *checked, const Function *entry, Machine *machine,
                    const Externals *externals, Execution *out) {
    Storage *s = &machine->storage;
    reset_storage(s, checked);
    if (s->fault) {
        return;
    }
    if (!entry->constant) {
        const Layout words = laid_out((size_t)START_WORDS * 8, 8);
        s->start = allocate_heap(s, words);
        const Cells state = access_memory(s, s->start, words, MODIFY);
        if (s->fault) {
            return;
        }
        for (size_t j = 0; j < START_WORDS; j++) {
            put_number(cells_at(state, j * 8), 8, 0);
        }
        externals->start(externals->context, s, state);
        if (s->fault) {
            return;
        }
    }
    const size_t calls = entry->constant ? (size_t)CONSTANT_CALLS : (size_t)FRAME_COUNT;
    uint64_t steps = entry->constant ? CONSTANT_STEPS : UINT64_MAX;
    size_t depth = 0;
    Frame *frame = enter(machine, NULL, depth, entry);
    if (!frame) {
        out->status = CALL_LIMIT;
        return;
    }
    s->root = frame->cells;
    const Instruction *i = entry->mir->blocks->first;
    while (!s->fault) {
        const Function *function = frame->function;
        out->function = function;
        out->at = i;
        const uint64_t cost = 1 + s->work / STEP_BYTES;
        s->work %= STEP_BYTES;
        if (steps < cost) {
            out->status = OUT_OF_STEPS;
            return;
        }
        steps -= cost;
        const Stack current = {.storage = s, .frame = frame};
        const Stack *stack = &current;
        const Mir *mir = function->mir;
        Cells dest = {0};
        Layout layout = laid_out(0, 1);
        if (i->dest != SIZE_MAX && i->kind >= COPY && i->kind <= INVOKE) {
            // A call returning Never may target a local of any type.
            if (!i->field && i->kind != INVOKE) {
                layout = mir->layouts[i->dest];
                dest = local_cells(stack, mir, i->dest);
            } else {
                layout = layout_of(i->type);
                dest = place_cells(stack, mir, i->dest, i->field, layout, MODIFY);
                if (s->fault) {
                    return;
                }
            }
        }
        const size_t width = layout.size;
        switch (i->kind) {
        case LIVE:
            unset_cells(s, local_cells(stack, mir, i->dest), mir->layouts[i->dest].size);
            break;
        case DEAD:
            end_local(s, &frame->locals, i->dest);
            break;
        case DEINIT:
            break;
        case DISCRIMINANT: {
            const Record *r = record_of(i->args[0].type);
            const Cells start =
                place_cells(stack, mir, i->args[0].slot, i->args[0].field, r->layout, OBSERVE);
            const Cells at = cells_at(start, r->tag.offset);
            if (r->tag.width == 8) {
                (void)get_word(s, at);
            } else {
                check_bytes(s, at, r->tag.width);
            }
            if (s->fault) {
                return;
            }
            const size_t index = variant_index(r, start.bytes);
            if (index >= r->variant_count) {
                storage_error(s, BAD_VALUE);
            }
            put_number(dest, width, index);
            break;
        }
        case MAKE_SLICE:
            if (dest.bytes) {
                const Word ptr = operand_word(mir, stack, &i->args[0]);
                const uint64_t length = read_value(mir, stack, &i->args[1]);
                put_word(dest, ptr);
                put_number(cells_at(dest, 8), 8, length);
            }
            break;
        case CAST:
        case COPY:
            if (dest.bytes) {
                copy_value(dest, mir, stack, &i->args[0]);
            }
            break;
        case REPEAT_VALUE:
            if (width) {
                const size_t size = layout_of(i->args[0].type).size;
                assert(size);
                copy_value(dest, mir, stack, &i->args[0]);
                for (size_t filled = size; filled < width;) {
                    const size_t take = filled < width - filled ? filled : width - filled;
                    transfer(s, cells_at(dest, filled), dest, take);
                    filled += take;
                }
            }
            break;
        case DYNAMIC_LAYOUT:
            if (dest.bytes) {
                const LayoutQuery query = value_layout(i);
                size_t bytes = query.bytes;
                if (query.kind == TABLE_LAYOUT) {
                    const VTable *table = dynamic_table(checked, stack, mir, &i->args[0]);
                    if (!table) {
                        return;
                    }
                    bytes = (size_t)table_word(checked, table, i->data.measured.word);
                } else if (query.kind == SLICE_SIZE) {
                    const Cells descriptor = place_cells(
                        stack, mir, i->args[0].slot, i->args[0].field, laid_out(16, 8), OBSERVE);
                    bytes *= (size_t)get_number(stack->storage, cells_at(descriptor, 8), 8);
                }
                put_number(dest, 8, bytes);
            }
            break;
        case SHADER_REF:
            // A comptime value that reaches one is refused.
            assert(externals);
            out->status = NO_SHADER;
            return;
        case FUNCTION_REF:
            // A comptime value that reaches one is refused.
            assert(externals);
            if (dest.bytes) {
                put_number(dest, 8, i->data.function->index + 1);
            }
            break;
        case QUERY_LAYOUT:
            if (dest.bytes) {
                put_number(dest, 8, layout_value(i));
            }
            break;
        case OFFSET:
            offset_pointer(stack, mir, i, dest);
            break;
        case LENGTH:
            if (dest.bytes) {
                put_number(dest, 8, sequence_length(stack, mir, &i->args[0]));
            }
            break;
        case UPCAST_TYPE:
            if (dest.bytes) {
                const VTable *table = dynamic_table(checked, stack, mir, &i->args[0]);
                if (!table) {
                    return;
                }
                const unsigned char *offset =
                    (const unsigned char *)checked->constants.data + table->offset + i->data.link;
                put_word(dest, operand_word(mir, stack, &i->args[0]));
                put_number(cells_at(dest, 8), 8, table->offset + read_bits(offset, 8));
            }
            break;
        case ERASE_TYPE:
            if (!i->data.erased.table) {
                storage_error(s, BAD_VALUE);
                return;
            }
            if (dest.bytes) {
                const Word ptr = i->data.erased.owned
                                     ? lent_address(checked, stack, mir, &i->args[0], 0)
                                     : operand_word(mir, stack, &i->args[0]);
                put_word(dest, ptr);
                put_number(cells_at(dest, 8), 8, i->data.erased.table->offset);
            }
            break;
        case TO_SLICE:
            if (dest.bytes) {
                put_word(dest, operand_word(mir, stack, &i->args[0]));
                put_number(cells_at(dest, 8), 8, array_length(*element_of(i->args[0].type)));
            }
            break;
        case ADDRESS:
            if (dest.bytes) {
                const Operand *of = &i->args[0];
                const uint64_t second = unsized(of->type) ? sequence_length(stack, mir, of) : 0;
                Word ptr = {0};
                if (of->slot == SIZE_MAX) {
                    ptr =
                        borrow_data(s, i->data.address.start, layout_of(of->type),
                                    (DataSource){.kind = GLOBAL_BYTES, .expr = i->data.address.of});
                } else {
                    ptr = lent_address(checked, stack, mir, of, second);
                }
                if (unsized(of->type)) {
                    put_number(cells_at(dest, 8), 8, second);
                }
                put_word(dest, ptr);
            }
            break;
        case ASSEMBLE:
            if (i->data.variant) {
                const Record *r = record_of(i->type);
                uint64_t tag = 0;
                if (tag_bits(r, i->data.variant->index, &tag)) {
                    put_number(cells_at(dest, r->tag.offset), r->tag.width, tag);
                }
            }
            for (size_t j = 0; j < i->arg_count; j++) {
                copy_value(cells_at(dest, field_offset(i->type, first_member(i) + j)), mir, stack,
                           &i->args[j]);
            }
            break;
        case CALCULATE: {
            if (reference(i->args[0].type) && element_of(i->args[0].type)->kind == STR_TYPE) {
                const Text x = text_value(mir, stack, &i->args[0]);
                const Text y = text_value(mir, stack, &i->args[1]);
                s->work += x.length;
                if (dest.bytes) {
                    put_number(dest, width, same_text(x, y) == (i->data.op == V_EQ));
                }
                break;
            }
            if (externals && address_sized(i->args[0].type) &&
                (i->data.op == V_EQ || i->data.op == V_NE)) {
                const Word left = operand_word(mir, stack, &i->args[0]);
                const Word right = operand_word(mir, stack, &i->args[1]);
                // A virtual address has an identity and cannot be zero. Its numeric value is
                // unknown.
                if (left.address != right.address && (left.address ? right.bits : left.bits)) {
                    storage_error(s, POINTER_AS_NUMBER);
                } else if (dest.bytes) {
                    const bool same = left.address == right.address && left.bits == right.bits;
                    put_number(dest, width, same == (i->data.op == V_EQ));
                }
                break;
            }
            const uint64_t a = read_value(mir, stack, &i->args[0]);
            const uint64_t b = i->data.op == V_NEG || i->data.op == V_NOT
                                   ? 0
                                   : read_value(mir, stack, &i->args[1]);
            uint64_t result = 0;
            if (!calculate(i, a, b, &result)) {
                const bool zero = (i->data.op == V_DIV || i->data.op == V_REM) && b == 0;
                out->trap = zero ? ZERO_DIVISION : OVERFLOW;
                out->status = PANICKED;
                return;
            }
            if (dest.bytes) {
                put_number(dest, width, stored_bits(i->type, result));
            }
            break;
        }
        case INTRINSIC: {
            uint64_t result = 0;
            if (!intrinsic(mir, i, stack, &result)) {
                out->trap = i->type.kind == CHARACTER ? NOT_CHAR : OVERFLOW;
                out->status = PANICKED;
                return;
            }
            if (dest.bytes) {
                put_number(dest, width, stored_bits(i->type, result));
            }
            break;
        }
        case INVOKE: {
            const Function *callee = i->data.call.callee;
            if (i->data.call.kind == CALL_ADDRESS) {
                const uint64_t id = read_value(mir, stack, &i->args[0]);
                const Function *target = checked->functions;
                while (target && target->index + 1 != id) {
                    target = target->next;
                }
                if (!target || !c_function(target) || !same_signature(target, callee)) {
                    storage_error(s, BAD_VALUE);
                    return;
                }
                callee = target;
            } else if (call_by_table(i)) {
                callee = dynamic_callee(checked, stack, mir, i);
            }
            if (!callee) {
                return;
            }
            if (!callee->mir) {
                if (i->data.call.kind == CALL_ADDRESS) {
                    if (!external_call(externals, stack, i, callee, dest, out)) {
                        return;
                    }
                } else if (!primitive_call(externals, stack, i, dest, out)) {
                    return;
                }
                i = i->target->first;
                continue;
            }
            Frame *entered = depth + 1 == calls ? NULL : enter(machine, frame, depth + 1, callee);
            if (!entered) {
                out->status = CALL_LIMIT;
                return;
            }
            frame->call = i;
            pass_arguments(stack, i, entered);
            frame = entered;
            ++depth;
            i = callee->mir->blocks->first;
            continue;
        }
        case DESTROY:
        case GOTO:
            i = i->target->first;
            continue;
        case ASSERT_VALUE:
            if (!read_value(mir, stack, &i->args[0])) {
                out->trap = i->data.trap;
                out->status = PANICKED;
                if (of_caller(i->data.trap)) {
                    caller_source(machine, depth, out);
                }
                if (entry->constant && i->data.trap == FINISH_PANIC && out->message.length) {
                    panic_source(checked, machine, depth, out);
                }
                return;
            }
            i = i->target->first;
            continue;
        case SWITCH: {
            const uint64_t key = read_value(mir, stack, &i->args[0]);
            const Switch *branch = &i->data.branch;
            size_t arm = 0;
            while (arm < branch->count && branch->cases[arm].value != key) {
                ++arm;
            }
            i = successor(i, arm)->first;
            continue;
        }
        case RET: {
            const Cells result = local_cells(stack, mir, 0);
            if (!depth) {
                out->bytes = result.bytes;
                out->status = FINISHED;
                return;
            }
            const Layout result_layout = mir->layouts[0];
            Frame *caller = frame_at(machine, --depth);
            const Instruction *call = caller->call;
            if (call->dest != SIZE_MAX && result_layout.size) {
                const Stack parent = {.storage = s, .frame = caller};
                const Cells into = place_cells(&parent, caller->function->mir, call->dest,
                                               call->field, result_layout, MODIFY);
                if (s->fault) {
                    return;
                }
                transfer(s, into, result, result_layout.size);
            }
            end_frame(s, frame->locals);
            frame = caller;
            i = call->target->first;
            continue;
        }
        }
        i = i->next;
    }
}
Execution evaluate_mir(Checked *checked, const Function *entry, const Externals *externals) {
    assert((entry->constant != NULL) == (externals == NULL));
    if (!checked->machine) {
        checked->machine = NEW(checked->program->arena, Machine, 1);
        *checked->machine = (Machine){0};
    }
    Execution out = {.function = entry, .message = {.arena = checked->program->arena}};
    execute(checked, entry, checked->machine, externals, &out);
    const Storage *s = &checked->machine->storage;
    if (s->fault) {
        out.status = INVALID_REFERENCE;
        out.why = s->fault;
    }
    return out;
}
