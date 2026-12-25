#include "interpret.h"
#include "base/bytes.h"
#include "float.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    unsigned char *data;
    size_t base, limit;
    jmp_buf *invalid;
} Stack;

// Zero is the null address. All offsets from the start of the stack are biased by a word.
static size_t read_index(const Stack *stack, const Mir *mir, size_t slot) {
    return (size_t)read_bits(stack->data + stack->base + mir->offsets[slot], 8);
}
static size_t locate(const Stack *stack, const Mir *mir, size_t base, const Projection *field) {
    if (!field) {
        return base;
    }
    const size_t parent = locate(stack, mir, base, field->parent);
    if (field->kind == FIELD_PATH) {
        if (field->member->offset > stack->limit - parent) {
            longjmp(*stack->invalid, 1);
        }
        return parent + field->member->offset;
    }
    if (field->kind == INDEX_PATH || field->kind == RANGE_PATH) {
        const size_t stride = stride_of(field);
        const size_t index = read_index(stack, mir, field->start);
        if (stride && index > (stack->limit - parent) / stride) {
            longjmp(*stack->invalid, 1);
        }
        return parent + index * stride;
    }
    if (parent > stack->limit - 8) {
        longjmp(*stack->invalid, 1);
    }
    const uint64_t pointer = read_bits(stack->data + parent, 8);
    if (pointer < FIRST_ADDRESS || pointer - FIRST_ADDRESS > stack->limit) {
        longjmp(*stack->invalid, 1);
    }
    return (size_t)pointer - FIRST_ADDRESS;
}
static size_t position(const Stack *stack, const Mir *mir, size_t slot, const Projection *field,
                       size_t width) {
    const size_t pos = locate(stack, mir, stack->base + mir->offsets[slot], field);
    if (pos > stack->limit || width > stack->limit - pos) {
        longjmp(*stack->invalid, 1);
    }
    return pos;
}
static size_t sequence_length(const Stack *stack, const Mir *mir, Operand of) {
    if (of.type.kind == ARRAY_TYPE) {
        return of.type.count;
    }
    const Projection *field = of.field;
    assert(field);
    if (field->kind == RANGE_PATH) {
        return read_index(stack, mir, field->end) - read_index(stack, mir, field->start);
    }
    assert(field->kind == DEREF_PATH);
    const size_t descriptor = position(stack, mir, of.slot, field->parent, 16);
    return (size_t)read_bits(stack->data + descriptor + 8, 8);
}
static uint64_t read_value(const Mir *mir, const Stack *stack, Operand op) {
    if (op.slot == SIZE_MAX) {
        return op.value;
    }
    const size_t size = layout_of(op.type).size;
    const size_t start = position(stack, mir, op.slot, op.field, size);
    return read_bits(stack->data + start, size) & mask_of(op.type);
}
static Text text_value(const Mir *mir, const Stack *stack, Operand op) {
    if (op.literal) {
        return op.literal->value.text;
    }
    const size_t descriptor = position(stack, mir, op.slot, op.field, 16);
    const uint64_t ptr = read_bits(stack->data + descriptor, 8);
    const size_t count = (size_t)read_bits(stack->data + descriptor + 8, 8);
    if (ptr < FIRST_ADDRESS || ptr - FIRST_ADDRESS > stack->limit ||
        count > stack->limit - (ptr - FIRST_ADDRESS)) {
        longjmp(*stack->invalid, 1);
    }
    return (Text){(const char *)stack->data + (ptr - FIRST_ADDRESS), count};
}
static void copy_value(unsigned char *dest, const Mir *mir, const Stack *stack, Operand value) {
    const size_t size = layout_of(value.type).size;
    if (value.literal) {
        memcpy(dest, stack->data + STACK_BYTES + value.value, size);
    } else if (value.slot == SIZE_MAX) {
        write_bits(dest, size, stored_bits(value.type, value.value));
    } else {
        memmove(dest, stack->data + position(stack, mir, value.slot, value.field, size), size);
    }
}
static bool calculate(const Instruction *i, uint64_t a, uint64_t b, uint64_t *result) {
    const Type type = i->left.type;
    if (type.kind == FLOAT) {
        *result = float_op(i->op, type.bits, a, b);
        return true;
    }
    const uint64_t mask = mask_of(type);
    const bool neg_a = negative(type, a), neg_b = negative(type, b);
    const uint64_t x = neg_a ? (0 - a) & mask : a, y = neg_b ? (0 - b) & mask : b;
    const bool minus = neg_a != neg_b;
    const uint64_t limit = type.kind == SIGNED ? (mask >> 1U) + (minus ? 1U : 0U) : mask;
    const bool less = minus ? neg_a : a < b;
    uint64_t r = 0;
    switch (i->op) {
    case V_ADD:
    case V_SUB: {
        const bool add = i->op == V_ADD;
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
        if (i->op == V_SHL) {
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
    const Builtin op = i->at->value.operation.op;
    const Type to = i->at->type, from = i->left.type;
    const uint64_t a = read_value(mir, stack, i->left);
    const uint64_t b = method_arity(op) ? read_value(mir, stack, i->right) : 0;
    const uint64_t mask = mask_of(to);
    switch (op) {
    case EXACT:
    case WRAPPING:
        return convert(from, to, a, op, result);
    case FITS: {
        uint64_t converted = 0;
        *result = convert(from, converted_type(i->at), a, op, &converted) ? 1U : 0U;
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
        *result =
            float_method(op, from.bits, a, b, op == MUL_ADD ? read_value(mir, stack, i->third) : 0);
        break;
    }
    return true;
}

typedef struct {
    const Function *function;
    const Instruction *call;
    size_t base;
} Frame;
struct Machine {
    Frame *frames;
    unsigned char *memory;
    size_t size;
};
static void run(const Checked *checked, const Function *entry, Machine *machine, Execution *out) {
    jmp_buf invalid;
    if (setjmp(invalid)) {
        out->status = INVALID_REFERENCE;
        return;
    }
    Arena *arena = checked->program->arena;
    const size_t capacity = STACK_BYTES;
    const size_t limit = capacity + checked->constants.length;
    if (machine->size < limit) {
        machine->size = limit <= SIZE_MAX - 65536 ? align_up(limit, 65536) : limit;
        machine->memory = NEW(arena, unsigned char, machine->size);
    }
    unsigned char *memory = machine->memory;
    if (checked->constants.length) {
        memcpy(memory + capacity, checked->constants.data, checked->constants.length);
        for (const Relocation *r = checked->relocations; r; r = r->next) {
            write_bits(memory + capacity + r->offset, 8, capacity + FIRST_ADDRESS + r->target);
        }
    }
    const size_t calls = entry->constant ? CONSTANT_CALLS : STACK_BYTES / sizeof(Frame);
    if (!machine->frames) {
        machine->frames = NEW(arena, Frame, calls);
    }
    Frame *frames = machine->frames;
    uint64_t steps = entry->constant ? CONSTANT_STEPS : UINT64_MAX;
    size_t depth = 0, base = 0;
    const Function *function = entry;
    const Instruction *i = entry->mir->blocks->first;
    out->function = entry;
    if (entry->mir->frame_size > STACK_BYTES) {
        out->status = CALL_LIMIT;
        return;
    }
    memset(memory, 0, layout_of(entry->result).size);
    for (;;) {
        out->function = function;
        out->at = i;
        if (!steps) {
            out->status = OUT_OF_STEPS;
            return;
        }
        --steps;
        const Stack frame = {.data = memory, .base = base, .limit = limit, .invalid = &invalid};
        const Stack *stack = &frame;
        const Mir *mir = function->mir;
        const size_t width =
            i->kind >= COPY && i->kind <= INVOKE ? layout_of(written_type(i)).size : 0;
        const size_t dest = i->dest == SIZE_MAX || i->kind >= DESTROY
                                ? SIZE_MAX
                                : position(stack, mir, i->dest, i->field, width);
        if (dest != SIZE_MAX && (dest > capacity || width > capacity - dest)) {
            longjmp(invalid, 1);
        }
        switch (i->kind) {
        case LIVE:
            memset(memory + dest, 0,
                   (mir->offsets[i->dest + 1] - mir->offsets[i->dest]) * sizeof(*memory));
            break;
        case DEAD:
        case DEINIT:
            break;
        case DISCRIMINANT: {
            const Record *r = i->left.type.record;
            const size_t start = position(stack, mir, i->left.slot, i->left.field, r->layout.size);
            write_bits(memory + dest, width, variant_index(r, memory + start));
            break;
        }
        case CAST:
        case COPY:
            if (i->dest != SIZE_MAX) {
                copy_value(memory + dest, mir, stack, i->left);
            }
            break;
        case REPEAT_VALUE:
            if (dest != SIZE_MAX && width) {
                const size_t size = layout_of(i->left.type).size;
                assert(size);
                copy_value(memory + dest, mir, stack, i->left);
                for (size_t filled = size; filled < width;) {
                    const size_t take = filled < width - filled ? filled : width - filled;
                    memcpy(memory + dest + filled, memory + dest, take);
                    filled += take;
                }
            }
            break;
        case QUERY_LAYOUT:
            if (dest != SIZE_MAX) {
                write_bits(memory + dest, 8, layout_value(i));
            }
            break;
        case OFFSET: {
            const Intrinsic op = i->at->value.callee->intrinsic;
            const uint64_t left = read_value(mir, stack, i->left),
                           right = read_value(mir, stack, i->right);
            const size_t stride = layout_of(*i->left.type.element).size;
            uint64_t value = 0;
            if (op == PTR_DISTANCE) {
                if (!stride) {
                    longjmp(invalid, 1);
                }
                value = left >= right ? (left - right) / stride : 0 - (right - left) / stride;
            } else {
                value = op == PTR_ADD ? left + right * stride : left - right * stride;
            }
            if (dest != SIZE_MAX) {
                write_bits(memory + dest, 8, value);
            }
            break;
        }
        case LENGTH:
            if (dest != SIZE_MAX) {
                write_bits(memory + dest, 8, sequence_length(stack, mir, i->left));
            }
            break;
        case ERASE_TYPE:
            if (!i->table) {
                longjmp(invalid, 1);
            }
            if (dest != SIZE_MAX) {
                const size_t ptr = i->at->kind == OWN
                                       ? position(stack, mir, i->left.slot, i->left.field,
                                                  layout_of(i->left.type).size) +
                                             FIRST_ADDRESS
                                       : read_value(mir, stack, i->left);
                write_bits(memory + dest, 8, ptr);
                write_bits(memory + dest + 8, 8, capacity + FIRST_ADDRESS + i->table->offset);
            }
            break;
        case TO_SLICE:
            if (dest != SIZE_MAX) {
                write_bits(memory + dest, 8, read_value(mir, stack, i->left));
                write_bits(memory + dest + 8, 8, i->left.type.element->count);
            }
            break;
        case ADDRESS: {
            if (dest != SIZE_MAX) {
                const Operand of = i->left;
                const size_t index = of.slot == SIZE_MAX ? capacity + i->constant
                                                         : position(stack, mir, of.slot, of.field,
                                                                    layout_of(of.type).size);
                if (unsized(of.type)) {
                    write_bits(memory + dest + 8, 8, sequence_length(stack, mir, of));
                }
                write_bits(memory + dest, 8, index + FIRST_ADDRESS);
            }
            break;
        }
        case ASSEMBLE: {
            if (i->at->kind == VARIANT) {
                const Record *r = i->at->type.record;
                uint64_t tag = 0;
                if (tag_bits(r, i->at->value.variant->index, &tag)) {
                    write_bits(memory + dest + r->tag.offset, r->tag.width, tag);
                }
            }
            for (size_t j = 0; j < input_count(i); j++) {
                copy_value(memory + dest + field_offset(i->at->type, field_start(i->at) + j), mir,
                           stack, i->args[j]);
            }
            break;
        }
        case CALCULATE: {
            if (reference(i->left.type) && i->left.type.element->kind == STR_TYPE) {
                const Text x = text_value(mir, stack, i->left),
                           y = text_value(mir, stack, i->right);
                const bool same =
                    x.length == y.length && (!x.length || !memcmp(x.data, y.data, x.length));
                if (dest != SIZE_MAX) {
                    write_bits(memory + dest, width, same == (i->op == V_EQ));
                }
                break;
            }
            const uint64_t a = read_value(mir, stack, i->left);
            const uint64_t b =
                i->op == V_NEG || i->op == V_NOT ? 0 : read_value(mir, stack, i->right);
            uint64_t result = 0;
            if (!calculate(i, a, b, &result)) {
                const bool zero = (i->op == V_DIV || i->op == V_REM) && b == 0;
                out->trap = zero ? ZERO_DIVISION : OVERFLOW;
                out->status = PANICKED;
                return;
            }
            if (i->dest != SIZE_MAX) {
                write_bits(memory + dest, width, stored_bits(written_type(i), result));
            }
            break;
        }
        case INTRINSIC: {
            uint64_t result = 0;
            if (!intrinsic(mir, i, stack, &result)) {
                out->trap = i->at->type.kind == CHARACTER ? NOT_CHAR : OVERFLOW;
                out->status = PANICKED;
                return;
            }
            if (i->dest != SIZE_MAX) {
                write_bits(memory + dest, width, stored_bits(written_type(i), result));
            }
            break;
        }
        case INVOKE: {
            const Function *callee = i->callee;
            if (i->method_slot) {
                const Operand obj = i->args[0];
                const size_t pos = position(stack, mir, obj.slot, obj.field, 16);
                const uint64_t address = read_bits(stack->data + pos + 8, 8);
                const VTable *table = checked->tables;
                while (table && address != capacity + FIRST_ADDRESS + table->offset) {
                    table = table->next;
                }
                if (!table || i->method_slot >= table->count ||
                    !same_type(table->object, reference(obj.type) ? *obj.type.element : obj.type) ||
                    !table->methods[i->method_slot]) {
                    longjmp(invalid, 1);
                }
                callee = table->methods[i->method_slot];
            }
            if (!callee->mir) {
                out->status = NO_EXTERNAL;
                return;
            }
            const size_t next = base + mir->frame_size;
            const size_t used = next + (depth + 1) * sizeof(Frame);
            if (depth == calls || used > STACK_BYTES ||
                callee->mir->frame_size > STACK_BYTES - used) {
                out->status = CALL_LIMIT;
                return;
            }
            frames[depth++] = (Frame){function, i, base};
            function = callee;
            if (function->arity != i->arity) {
                longjmp(invalid, 1);
            }
            memset(memory + next, 0, layout_of(function->result).size);
            for (size_t a = 0; a < function->arity; a++) {
                Operand arg = i->args[a];
                if (!a && i->method_slot) {
                    arg.type = primitive("usize");
                    if (callee->enclosing && !reference(callee->params[0].type)) {
                        const size_t size = layout_of(callee->params[0].type).size;
                        const uint64_t ptr = read_value(mir, stack, arg);
                        if (ptr < FIRST_ADDRESS || ptr - FIRST_ADDRESS > stack->limit ||
                            size > stack->limit - (ptr - FIRST_ADDRESS)) {
                            longjmp(invalid, 1);
                        }
                        memcpy(memory + next + function->mir->offsets[1],
                               memory + (ptr - FIRST_ADDRESS), size);
                        continue;
                    }
                }
                copy_value(memory + next + function->mir->offsets[a + 1], mir, stack, arg);
            }
            base = next;
            i = function->mir->blocks->first;
            continue;
        }
        case DESTROY:
        case GOTO:
            i = i->target->first;
            continue;
        case ASSERT_VALUE:
            if (!read_value(mir, stack, i->left)) {
                out->trap = i->trap;
                out->status = PANICKED;
                return;
            }
            i = i->target->first;
            continue;
        case SWITCH:
            i = (read_value(mir, stack, i->left) == i->case_value ? i->target : i->other)->first;
            continue;
        case RET: {
            const size_t size = layout_of(function->result).size;
            if (!depth) {
                out->bytes = memory + base;
                out->status = FINISHED;
                return;
            }
            const Frame caller = frames[--depth];
            base = caller.base;
            function = caller.function;
            if (caller.call->dest != SIZE_MAX && size) {
                memcpy(memory + base + function->mir->offsets[caller.call->dest],
                       memory + frame.base, size);
            }
            i = caller.call->target->first;
            continue;
        }
        }
        i = i->next;
    }
}
Execution evaluate_constant(Checked *checked, const Function *entry) {
    assert(entry->constant);
    if (!checked->machine) {
        checked->machine = NEW(checked->program->arena, Machine, 1);
        *checked->machine = (Machine){0};
    }
    Execution out = {0};
    run(checked, entry, checked->machine, &out);
    return out;
}
int interpret(const Checked *checked, Buffer *diagnostics) {
    Execution out = {0};
    Machine machine = {0};
    run(checked, checked->entry, &machine, &out);
    switch (out.status) {
    case FINISHED:
        return layout_of(checked->entry->result).size ? (int)*out.bytes : 0;
    case PANICKED:
        trap_text(diagnostics, out.function, out.at->at, out.trap);
        return 101;
    case CALL_LIMIT:
        trap_text(diagnostics, out.function, out.at ? out.at->at : out.function->body, STACK_FULL);
        break;
    case INVALID_REFERENCE:
        write_string(diagnostics, "error: the interpreter read an invalid reference\n");
        break;
    case NO_EXTERNAL:
        write_string(diagnostics, "error: the interpreter has no external function `");
        write_string(diagnostics, out.at->callee->name);
        write_string(diagnostics, "` of these types\n");
        break;
    case OUT_OF_STEPS:
        write_string(diagnostics, "error: the interpreter ran out of steps\n");
        break;
    }
    return 1;
}
