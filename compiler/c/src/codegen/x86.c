#include "image.h"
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

static void load(Buffer *out, Operand value) {
    if (value.slot == SIZE_MAX) {
        uint64_t bits = value.value;
        if (negative(value.type, bits)) {
            bits |= ~mask_of(value.type);
        }
        BYTES(out, "\x48\xb8");
        little(out, bits, 8);
    } else {
        BYTES(out, "\x48\x8b\x85");
        little(out, 0U - 8U * (value.slot + 1), 4);
    }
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

static void calculate(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    const Type type = i->left.type;
    const bool sign = type.kind == SIGNED;
    if (i->op != V_NEG && i->op != V_NOT) {
        load(out, i->right);
        BYTES(out, "\x48\x89\xc1");
    }
    load(out, i->left);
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
    if (type.bits < 64) {
        BYTES(out, "\x48\x89\xc1");
        normalize(out, type);
        BYTES(out, "\x48\x39\xc8");
        trap_if(e, i, 0x85, OVERFLOW);
    }
}

static void jump(Emitter *e, const BasicBlock *block) {
    BYTES(e->code, "\xe9");
    relative(e, &e->blocks[block->id]);
}
static void emit(Emitter *e, const Instruction *i) {
    Buffer *out = e->code;
    switch (i->kind) {
    case LIVE:
    case DEAD:
        break;
    case COPY:
    case MOVE:
        load(out, i->left);
        store(out, i->dest);
        break;
    case CALCULATE:
        calculate(e, i);
        store(out, i->dest);
        break;
    case INVOKE:
        for (size_t a = i->callee->arity; a; a--) {
            load(out, i->args[a - 1]);
            BYTES(out, "\x50");
        }
        BYTES(out, "\xe8");
        relative(e, &e->entries[i->callee->index]);
        if (i->callee->arity) {
            BYTES(out, "\x48\x81\xc4");
            little(out, 8 * i->callee->arity, 4);
        }
        store(out, i->dest);
        jump(e, i->target);
        break;
    case GOTO:
        jump(e, i->target);
        break;
    case SWITCH:
        load(out, i->left);
        BYTES(out, "\x48\x85\xc0\x0f\x84");
        relative(e, &e->blocks[i->target->id]);
        jump(e, i->other);
        break;
    case RET:
        if (e->function->result.kind == UNIT) {
            BYTES(out, "\x31\xc0");
        } else {
            load(out, (Operand){.type = e->function->result, .slot = 0});
        }
        BYTES(out, "\xc9\xc3");
        break;
    }
}

bool x86_linux(const Checked *checked, Buffer *image) {
    Emitter e = {.code = image, .entries = NEW(image->arena, size_t, checked->count)};
    BYTES(image, "\xe8");
    relative(&e, &e.entries[checked->entry->index]);
    BYTES(image, "\x89\xc7\xb8\x3c\0\0\0\x0f\x05");
    for (const Function *f = checked->functions; f; f = f->next) {
        if (f->mir->count > (INT32_MAX - 16) / 8) {
            return false;
        }
        e.function = f;
        e.entries[f->index] = image->length;
        e.blocks = NEW(image->arena, size_t, f->mir->block_count);
        BYTES(image, "\x55\x48\x89\xe5\x48\x81\xec");
        little(image, f->mir->count * 8, 4);
        for (size_t a = 0; a < f->arity; a++) {
            BYTES(image, "\x48\x8b\x85");
            little(image, 16 + a * 8, 4);
            store(image, a + 1);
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
