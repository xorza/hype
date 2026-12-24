#include "image.h"
#include "sema/float.h"
#include <stdlib.h>

#define BYTES(out, code) append((out), (Text){(code), sizeof(code) - 1})

static size_t displacement(Buffer *out) {
    const size_t at = out->length;
    little(out, 0, 4);
    return at;
}
static void resolve(Buffer *out, size_t at, size_t to) {
    patch(out, at, to - (at + 4), 4);
}
static void relative(Emitter *e, const size_t *to) {
    Fixup *fix = NEW(e->code->arena, Fixup, 1);
    *fix = (Fixup){displacement(e->code), to, e->fixups};
    e->fixups = fix;
}

static void trap_if(Emitter *e, const Instruction *i, unsigned condition, Trap trap) {
    Buffer *out = e->code;
    BYTES(out, "\x0f");
    little(out, condition ^ 1U, 1);
    const size_t skip = displacement(out);
    BYTES(out, "\xb8\x01\0\0\0\xbf\x02\0\0\0\x48\x8d\x35");
    const size_t address = displacement(out);
    BYTES(out, "\xba");
    const size_t length = displacement(out);
    BYTES(out, "\x0f\x05\xbf\x65\0\0\0\xb8\x3c\0\0\0\x0f\x05");
    const size_t start = out->length;
    trap_text(out, e->function, i->at, trap);
    resolve(out, address, start);
    patch(out, length, out->length - start, 4);
    resolve(out, skip, out->length);
}

static void load_word(const Emitter *e, Operand value, size_t index) {
    Buffer *out = e->code;
    if (value.slot == SIZE_MAX) {
        uint64_t bits = value.value;
        if (negative(value.type, bits)) {
            bits |= ~mask_of(value.type);
        }
        BYTES(out, "\x48\xb8");
        little(out, bits, 8);
    } else {
        BYTES(out, "\x48\x8b\x85");
        little(out, 0U - 8U * (word_at(e->function->mir, value.slot, value.field) + index + 1), 4);
    }
}
static void load(const Emitter *e, Operand value) {
    load_word(e, value, 0);
}
static void store(Buffer *out, size_t slot) {
    if (slot == SIZE_MAX) {
        return;
    }
    BYTES(out, "\x48\x89\x85");
    little(out, 0U - 8U * (slot + 1), 4);
}
static void normalize(Buffer *out, Type type) {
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

static void divide(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    const bool rem = i->op == V_REM;
    BYTES(out, "\x48\x85\xc9");
    trap_if(e, i, 0x84, ZERO_DIVISION);
    if (i->left.type.kind == SIGNED) {
        BYTES(out, "\x48\x83\xf9\xff\x0f\x85");
        const size_t normal = displacement(out);
        if (rem) {
            BYTES(out, "\x31\xd2");
        } else {
            BYTES(out, "\x48\xf7\xd8");
            trap_if(e, i, 0x80, OVERFLOW);
        }
        BYTES(out, "\xe9");
        const size_t end = displacement(out);
        resolve(out, normal, out->length);
        BYTES(out, "\x48\x99\x48\xf7\xf9");
        resolve(out, end, out->length);
    } else {
        BYTES(out, "\x31\xd2\x48\xf7\xf1");
    }
    if (rem) {
        BYTES(out, "\x48\x89\xd0");
    }
}

static void floating(Buffer *out, Tag op, unsigned width) {
    if (op == V_NEG) {
        BYTES(out, "\x48\x0f\xba\xf8");
        little(out, width - 1, 1);
        return;
    }
    const bool comparison = op >= V_EQ && op <= V_GE;
    if (op == V_GT || op == V_GE) {
        BYTES(out, "\x48\x91");
    }
    BYTES(out, "\x66\x48\x0f\x6e\xc0\x66\x48\x0f\x6e\xc9");
    little(out, width == 32 ? 0xf3U : 0xf2U, 1);
    BYTES(out, "\x0f");
    if (comparison) {
        static const unsigned predicates[] = {0, 4, 1, 2, 1, 2};
        BYTES(out, "\xc2\xc1");
        little(out, predicates[op - V_EQ], 1);
        BYTES(out, "\x66\x0f\x7e\xc0\x83\xe0\x01");
        return;
    }
    switch (op) {
    case V_ADD:
        BYTES(out, "\x58");
        break;
    case V_SUB:
        BYTES(out, "\x5c");
        break;
    case V_MUL:
        BYTES(out, "\x59");
        break;
    case V_DIV:
        BYTES(out, "\x5e");
        break;
    default:
        abort();
    }
    BYTES(out, "\xc1\x66\x48\x0f\x7e\xc0");
}
static void checked_width(Emitter *e, const Instruction *i, Type to) {
    if (to.bits == 64) {
        return;
    }
    Buffer *out = e->code;
    BYTES(out, "\x48\x89\xc1");
    normalize(out, to);
    BYTES(out, "\x48\x39\xc8");
    trap_if(e, i, 0x85, OVERFLOW);
}

static void calculate(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    const Type type = i->left.type;
    const bool sign = type.kind == SIGNED;
    if (i->op != V_NEG && i->op != V_NOT) {
        load(e, i->right);
        BYTES(out, "\x48\x89\xc1");
    }
    load(e, i->left);
    if (type.kind == FLOAT) {
        floating(out, i->op, type.bits);
        return;
    }
    if (i->op >= V_EQ && i->op <= V_GE) {
        static const unsigned signed_codes[] = {0x94, 0x95, 0x9c, 0x9e, 0x9f, 0x9d};
        static const unsigned unsigned_codes[] = {0x94, 0x95, 0x92, 0x96, 0x97, 0x93};
        BYTES(out, "\x48\x39\xc8\x0f");
        little(out, (sign ? signed_codes : unsigned_codes)[i->op - V_EQ], 1);
        BYTES(out, "\xc0\x0f\xb6\xc0");
        return;
    }
    switch (i->op) {
    case V_NEG:
        BYTES(out, "\x48\xf7\xd8");
        break;
    case V_NOT:
        BYTES(out, "\x48\xf7\xd0");
        normalize(out, type);
        return;
    case V_ADD:
        BYTES(out, "\x48\x01\xc8");
        break;
    case V_SUB:
        BYTES(out, "\x48\x29\xc8");
        break;
    case V_MUL:
        if (sign) {
            BYTES(out, "\x48\x0f\xaf\xc1");
        } else {
            BYTES(out, "\x48\xf7\xe1");
        }
        break;
    case V_DIV:
    case V_REM:
        divide(e, i);
        break;
    case V_BIT_AND:
        BYTES(out, "\x48\x21\xc8");
        return;
    case V_BIT_OR:
        BYTES(out, "\x48\x09\xc8");
        return;
    case V_BIT_XOR:
        BYTES(out, "\x48\x31\xc8");
        return;
    case V_SHL:
    case V_SHR:
        BYTES(out, "\x48\x83\xf9");
        little(out, type.bits, 1);
        trap_if(e, i, 0x83, OVERFLOW);
        BYTES(out, "\x48\xd3");
        little(out, i->op == V_SHL ? 0xe0U : sign ? 0xf8U : 0xe8U, 1);
        normalize(out, type);
        return;
    default:
        abort();
    }
    if (i->op != V_DIV && i->op != V_REM) {
        trap_if(e, i, sign ? 0x80U : 0x82U, OVERFLOW);
    }
    checked_width(e, i, type);
}

static void int_to_float(Buffer *out, Type from, unsigned width) {
    const unsigned prefix = width == 32 ? 0xf3U : 0xf2U;
    size_t done = 0;
    if (from.kind == UNSIGNED && from.bits == 64) {
        // For the unsigned upper half, retain any lost bit in the low bit
        // of the half so that conversion rounds once, then double exactly.
        BYTES(out, "\x48\x85\xc0\x0f\x89");
        const size_t low = displacement(out);
        BYTES(out, "\x48\x89\xc1\x83\xe1\x01\x48\xd1\xe8\x48\x09\xc8");
        little(out, prefix, 1);
        BYTES(out, "\x48\x0f\x2a\xc0");
        little(out, prefix, 1);
        BYTES(out, "\x0f\x58\xc0\xe9");
        done = displacement(out);
        resolve(out, low, out->length);
    }
    little(out, prefix, 1);
    BYTES(out, "\x48\x0f\x2a\xc0");
    if (done) {
        resolve(out, done, out->length);
    }
    BYTES(out, "\x66\x48\x0f\x7e\xc0");
}
static void compare_double(Buffer *out, uint64_t limit) {
    BYTES(out, "\x48\xb8");
    little(out, limit, 8);
    BYTES(out, "\x66\x48\x0f\x6e\xc8\x66\x0f\x2e\xc1");
}
static void float_to_int(Emitter *e, const Instruction *i, Type to) {
    Buffer *out = e->code;
    if (i->left.type.bits == 32) {
        BYTES(out, "\xf3\x0f\x5a\xc0");
    }
    // The lower comparison also rejects unordered inputs. A negative
    // fraction greater than -1 truncates to unsigned zero.
    if (to.kind == UNSIGNED) {
        compare_double(out, UINT64_C(0xbff0000000000000));
        trap_if(e, i, 0x86, OVERFLOW);
    } else {
        compare_double(out, UINT64_C(0xc3e0000000000000));
        trap_if(e, i, 0x82, OVERFLOW);
    }
    size_t done = 0;
    if (to.kind == UNSIGNED && to.bits == 64) {
        compare_double(out, UINT64_C(0x43f0000000000000));
        trap_if(e, i, 0x83, OVERFLOW);
        compare_double(out, UINT64_C(0x43e0000000000000));
        BYTES(out, "\x0f\x82");
        const size_t low = displacement(out);
        BYTES(out, "\xf2\x0f\x5c\xc1\xf2\x48\x0f\x2c\xc0\x48\x0f\xba\xe8\x3f\xe9");
        done = displacement(out);
        resolve(out, low, out->length);
    } else {
        compare_double(out, UINT64_C(0x43e0000000000000));
        trap_if(e, i, 0x83, OVERFLOW);
    }
    BYTES(out, "\xf2\x48\x0f\x2c\xc0");
    if (done) {
        resolve(out, done, out->length);
    }
    checked_width(e, i, to);
}
static void convert(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    const Type from = i->left.type, to = i->at->type;
    if (i->at->value.builtin == WRAPPING) {
        normalize(out, to);
    } else if (to.kind == CHARACTER) {
        BYTES(out, "\x48\x3d\xff\xff\x10\x00");
        trap_if(e, i, 0x87, NOT_CHAR);
        BYTES(out, "\x48\x8d\x88\x00\x28\xff\xff\x48\x81\xf9\x00\x08\x00\x00");
        trap_if(e, i, 0x82, NOT_CHAR);
    } else if (from.kind == FLOAT) {
        BYTES(out, "\x66\x48\x0f\x6e\xc0");
        if (to.kind != FLOAT) {
            float_to_int(e, i, to);
        } else if (from.bits != to.bits) {
            if (to.bits == 32) {
                // Reject the unsigned interval [F32_OVERFLOW, infinity)
                // after clearing the sign. NaNs and infinities pass through.
                BYTES(out, "\x48\x0f\xba\xf0\x3f\x48\xb9");
                little(out, F32_OVERFLOW, 8);
                BYTES(out, "\x48\x29\xc8\x48\xb9");
                little(out, F64_INFINITY - F32_OVERFLOW, 8);
                BYTES(out, "\x48\x39\xc8");
                trap_if(e, i, 0x82, OVERFLOW);
            }
            little(out, from.bits == 32 ? 0xf3U : 0xf2U, 1);
            BYTES(out, "\x0f\x5a\xc0");
            if (to.bits == 32) {
                BYTES(out, "\x66\x0f\x7e\xc0");
            } else {
                BYTES(out, "\x66\x48\x0f\x7e\xc0");
            }
        }
    } else if (to.kind == FLOAT) {
        int_to_float(out, from, to.bits);
    } else {
        if ((from.kind == SIGNED) != (to.kind == SIGNED)) {
            BYTES(out, "\x48\x85\xc0");
            trap_if(e, i, 0x88, OVERFLOW);
        }
        checked_width(e, i, to);
    }
}
static void intrinsic(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    const Builtin op = i->at->value.builtin;
    const Type type = i->left.type;
    if (op == MUL_ADD) {
        load(e, i->third);
        BYTES(out, "\x66\x48\x0f\x6e\xd0");
        load(e, i->right);
        BYTES(out, "\x66\x48\x0f\x6e\xc8");
    } else if (method_arity(op)) {
        load(e, i->right);
        BYTES(out, "\x48\x89\xc1");
    }
    load(e, i->left);
    switch (op) {
    case EXACT:
    case WRAPPING:
        convert(e, i);
        return;
    case WRAP_ADD:
    case WRAP_SUB:
    case WRAP_MUL:
        if (op == WRAP_ADD) {
            BYTES(out, "\x48\x01\xc8");
        } else if (op == WRAP_SUB) {
            BYTES(out, "\x48\x29\xc8");
        } else {
            BYTES(out, "\x48\x0f\xaf\xc1");
        }
        normalize(out, type);
        return;
    case COUNT_ONES:
        BYTES(out, "\xf3\x48\x0f\xb8\xc0");
        return;
    case LEADING_ZEROS:
        BYTES(out, "\xf3\x48\x0f\xbd\xc0\x83\xe8");
        little(out, 64 - type.bits, 1);
        return;
    case TRAILING_ZEROS:
        if (type.bits < 64) {
            BYTES(out, "\x48\x0f\xba\xe8");
            little(out, type.bits, 1);
        }
        BYTES(out, "\xf3\x48\x0f\xbc\xc0");
        return;
    default:
        break;
    }
    BYTES(out, "\x66\x48\x0f\x6e\xc0");
    if (op == SQUARE_ROOT) {
        little(out, type.bits == 32 ? 0xf3U : 0xf2U, 1);
        BYTES(out, "\x0f\x51\xc0");
    } else if (op == MUL_ADD) {
        BYTES(out, "\xc4\xe2");
        little(out, type.bits == 32 ? 0x71U : 0xf1U, 1);
        BYTES(out, "\xa9\xc2");
    } else {
        BYTES(out, "\x66\x0f\x3a");
        little(out, type.bits == 32 ? 0x0aU : 0x0bU, 1);
        BYTES(out, "\xc0");
        little(out, (unsigned)(op - FLOOR) + 1U, 1);
    }
    BYTES(out, "\x66\x48\x0f\x7e\xc0");
}

static void jump(Emitter *e, const BasicBlock *block) {
    BYTES(e->code, "\xe9");
    relative(e, &e->blocks[block->id]);
}
static void copy_value(const Emitter *e, size_t dest, Operand arg) {
    for (size_t j = 0; j < words(arg.type); j++) {
        load_word(e, arg, j);
        store(e->code, dest + j);
    }
}

static void emit(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    const size_t dest = word_at(e->function->mir, i->dest, i->field);
    switch (i->kind) {
    case LIVE:
    case DEAD:
        break;
    case COPY:
        if (dest != SIZE_MAX) {
            copy_value(e, dest, i->left);
        }
        break;
    case ASSEMBLE: {
        const Record *type = i->at->type.record;
        if (!type->count) {
            BYTES(out, "\x31\xc0");
            store(out, dest);
        }
        for (size_t j = 0; j < type->count; j++) {
            copy_value(e, dest + type->members[j].offset, i->args[j]);
        }
        break;
    }
    case CALCULATE:
        calculate(e, i);
        store(out, dest);
        break;
    case INTRINSIC:
        intrinsic(e, i);
        store(out, dest);
        break;
    case INVOKE: {
        size_t pushed = 0;
        for (size_t a = i->callee->arity; a; a--) {
            const Operand arg = i->args[a - 1];
            for (size_t j = words(arg.type); j; j--) {
                load_word(e, arg, j - 1);
                BYTES(out, "\x50");
                ++pushed;
            }
        }
        // Multiword results are returned to a caller-owned stack slot.
        const bool indirect = words(i->callee->result) > 1;
        if (indirect) {
            BYTES(out, "\x48\x8d\x85");
            little(out, 0U - 8U * (dest + 1), 4);
            BYTES(out, "\x50");
            ++pushed;
        }
        BYTES(out, "\xe8");
        relative(e, &e->entries[i->callee->index]);
        if (pushed) {
            BYTES(out, "\x48\x81\xc4");
            little(out, pushed * 8, 4);
        }
        if (!indirect) {
            store(out, dest);
        }
        jump(e, i->target);
        break;
    }
    case DESTROY:
    case GOTO:
        jump(e, i->target);
        break;
    case SWITCH:
        load(e, i->left);
        BYTES(out, "\x48\x85\xc0\x0f\x84");
        relative(e, &e->blocks[i->target->id]);
        jump(e, i->other);
        break;
    case RET:
        if (words(e->function->result) > 1) {
            BYTES(out, "\x48\x8b\x4d\x10");
            const Operand result = {.type = e->function->result, .slot = 0};
            for (size_t j = 0; j < words(result.type); j++) {
                load_word(e, result, j);
                BYTES(out, "\x48\x89\x81");
                little(out, 0U - 8U * j, 4);
            }
        } else if (e->function->result.kind == UNIT) {
            BYTES(out, "\x31\xc0");
        } else {
            load(e, (Operand){.type = e->function->result, .slot = 0});
        }
        BYTES(out, "\xc9\xc3");
        break;
    }
}

bool x86_linux(const Checked *checked, const bool *reachable, Buffer *image) {
    Emitter e = {.code = image, .entries = NEW(image->arena, size_t, checked->count)};
    BYTES(image, "\xe8");
    relative(&e, &e.entries[checked->entry->index]);
    BYTES(image, "\x89\xc7\xb8\x3c\0\0\0\x0f\x05");
    for (const Function *f = checked->functions; f; f = f->next) {
        if (!reachable[f->index]) {
            continue;
        }
        if (f->mir->word_count > (INT32_MAX - 24) / 8) {
            return false;
        }
        e.function = f;
        e.entries[f->index] = image->length;
        e.blocks = NEW(image->arena, size_t, f->mir->block_count);
        BYTES(image, "\x55\x48\x89\xe5\x48\x81\xec");
        little(image, f->mir->word_count * 8, 4);
        const size_t result_words = words(f->result);
        const size_t start = result_words > 1 ? 24 : 16;
        for (size_t word = result_words; word < f->mir->offsets[f->arity + 1]; word++) {
            BYTES(image, "\x48\x8b\x85");
            little(image, start + (word - result_words) * 8, 4);
            store(image, word);
        }
        for (const BasicBlock *block = f->mir->blocks; block; block = block->next) {
            e.blocks[block->id] = image->length;
            for (const Instruction *i = block->first; i; i = i->next) {
                emit(&e, i);
            }
            if (image->length > INT32_MAX) {
                return false;
            }
        }
    }
    for (const Fixup *fix = e.fixups; fix; fix = fix->next) {
        resolve(image, fix->at, *fix->destination);
    }
    return true;
}
