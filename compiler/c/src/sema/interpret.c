#include "float.h"
#include "mir.h"
#include <stdlib.h>
#include <string.h>

static uint64_t read_value(const Mir *mir, const uint64_t *slots, Operand op) {
    return op.slot == SIZE_MAX ? op.value : slots[word_at(mir, op.slot, op.field)];
}

static void copy_value(uint64_t *dest, const Mir *mir, const uint64_t *slots, Operand value) {
    if (value.slot == SIZE_MAX) {
        *dest = value.value;
    } else {
        memmove(dest, slots + word_at(mir, value.slot, value.field),
                words(value.type) * sizeof(*dest));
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

static bool intrinsic(const Mir *mir, const Instruction *i, const uint64_t *slots,
                      uint64_t *result) {
    const Builtin op = i->at->value.builtin;
    const Type to = i->at->type, from = i->left.type;
    const uint64_t a = read_value(mir, slots, i->left);
    const uint64_t b = method_arity(op) ? read_value(mir, slots, i->right) : 0;
    const uint64_t mask = mask_of(to);
    switch (op) {
    case EXACT:
    case WRAPPING: {
        if (from.kind == FLOAT || to.kind == FLOAT) {
            return convert_float(from, to, a, result);
        }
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
            float_method(op, from.bits, a, b, op == MUL_ADD ? read_value(mir, slots, i->third) : 0);
        break;
    }
    return true;
}

typedef struct {
    const Function *function;
    const Instruction *call;
    size_t base;
} Frame;
int interpret(const Function *entry, Buffer *diagnostics) {
    enum { STACK_BYTES = 8 * 1024 * 1024 };
    Arena *arena = diagnostics->arena;
    uint64_t *memory = NEW(arena, uint64_t, STACK_BYTES / sizeof(uint64_t));
    Frame *frames = NEW(arena, Frame, STACK_BYTES / sizeof(Frame));
    size_t depth = 0, base = 0;
    const Function *function = entry;
    const Instruction *i = entry->mir->blocks->first;
    if (entry->mir->word_count > STACK_BYTES / sizeof(uint64_t)) {
        trap_text(diagnostics, entry, entry->body, STACK_FULL);
        return 1;
    }
    memory[0] = 0;
    for (;;) {
        uint64_t *slots = memory + base;
        const Mir *mir = function->mir;
        const size_t dest = word_at(mir, i->dest, i->field);
        switch (i->kind) {
        case LIVE:
            memset(slots + dest, 0, (mir->offsets[i->dest + 1] - dest) * sizeof(*slots));
            break;
        case DEAD:
            break;
        case COPY:
            if (i->dest != SIZE_MAX) {
                copy_value(slots + dest, mir, slots, i->left);
            }
            break;
        case ASSEMBLE: {
            const Record *type = i->at->type.record;
            for (size_t j = 0; j < type->count; j++) {
                copy_value(slots + dest + type->members[j].offset, mir, slots, i->args[j]);
            }
            break;
        }
        case CALCULATE: {
            const uint64_t a = read_value(mir, slots, i->left);
            const uint64_t b =
                i->op == V_NEG || i->op == V_NOT ? 0 : read_value(mir, slots, i->right);
            uint64_t result = 0;
            if (!calculate(i, a, b, &result)) {
                const bool zero = (i->op == V_DIV || i->op == V_REM) && b == 0;
                trap_text(diagnostics, function, i->at, zero ? ZERO_DIVISION : OVERFLOW);
                return 101;
            }
            if (i->dest != SIZE_MAX) {
                slots[dest] = result;
            }
            break;
        }
        case INTRINSIC: {
            uint64_t result = 0;
            if (!intrinsic(mir, i, slots, &result)) {
                trap_text(diagnostics, function, i->at,
                          i->at->type.kind == CHARACTER ? NOT_CHAR : OVERFLOW);
                return 101;
            }
            if (i->dest != SIZE_MAX) {
                slots[dest] = result;
            }
            break;
        }
        case INVOKE: {
            if (!i->callee->mir) {
                write_string(diagnostics, "error: the interpreter has no external function `");
                write_string(diagnostics, i->callee->name);
                write_string(diagnostics, "` of these types\n");
                return 1;
            }
            const size_t next = base + mir->word_count;
            const size_t used = next * sizeof(*slots) + (depth + 1) * sizeof(Frame);
            if (used > STACK_BYTES ||
                i->callee->mir->word_count > (STACK_BYTES - used) / sizeof(*slots)) {
                trap_text(diagnostics, function, i->at, STACK_FULL);
                return 1;
            }
            frames[depth++] = (Frame){function, i, base};
            function = i->callee;
            memset(memory + next, 0, words(function->result) * sizeof(*memory));
            for (size_t a = 0; a < function->arity; a++) {
                copy_value(memory + next + function->mir->offsets[a + 1], mir, slots, i->args[a]);
            }
            base = next;
            i = function->mir->blocks->first;
            continue;
        }
        case DESTROY:
        case GOTO:
            i = i->target->first;
            continue;
        case SWITCH:
            i = (read_value(mir, slots, i->left) ? i->other : i->target)->first;
            continue;
        case RET: {
            const uint64_t result = function->result.kind == UNIT ? 0 : slots[0];
            if (!depth) {
                return (int)result;
            }
            const Frame caller = frames[--depth];
            base = caller.base;
            function = caller.function;
            memcpy(memory + base + function->mir->offsets[caller.call->dest], slots,
                   mir->offsets[1] * sizeof(*memory));
            i = caller.call->target->first;
            continue;
        }
        }
        i = i->next;
    }
}
