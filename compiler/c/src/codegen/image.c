#include "image.h"
#include "arm.h"
#include "base/bytes.h"
#include "sema/scope.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

void patch(Buffer *out, size_t at, uint64_t value, size_t bytes) {
    assert(bytes <= sizeof(value));
    assert(at + bytes <= out->length);
    write_bits((unsigned char *)out->data + at, bytes, value);
}
void little(Buffer *out, uint64_t value, size_t bytes) {
    const size_t at = out->length;
    repeat(out, 0, bytes);
    patch(out, at, value, bytes);
}

static void elf(Buffer *out, Arch arch) {
    enum { HEADER = 64, PROGRAM = 56, ENTRY = HEADER + 3 * PROGRAM };
    append(out, (Text){"\177ELF\2\1\1", 7});
    repeat(out, 0, 9);
    little(out, 2, 2);
    little(out, arch == ARCH_X86_64 ? 62U : 183U, 2);
    little(out, 1, 4);
    little(out, 0, 8);
    little(out, HEADER, 8);
    repeat(out, 0, 12);
    little(out, HEADER, 2);
    little(out, PROGRAM, 2);
    little(out, 3, 2);
    repeat(out, 0, 6);
    assert(out->length == HEADER);
    little(out, 1, 4);
    little(out, 5, 4);
    little(out, 0, 8);
    little(out, ELF_BASE, 8);
    little(out, ELF_BASE, 8);
    repeat(out, 0, 16);
    little(out, SEGMENT_ALIGN, 8);
    little(out, 1, 4);
    little(out, 6, 4);
    repeat(out, 0, 32);
    little(out, STATE_SIZE, 8);
    little(out, SEGMENT_ALIGN, 8);
    little(out, 0x6474e551, 4);
    little(out, 6, 4);
    repeat(out, 0, PROGRAM - 8);
    assert(out->length == ENTRY);
}

static int by_offset(const void *a, const void *b) {
    const size_t x = *(const size_t *)a, y = *(const size_t *)b;
    return (x > y) - (x < y);
}
Offsets relocation_offsets(Buffer *image, const Relocation *first, size_t data) {
    size_t count = 0;
    for (const Relocation *r = first; r; r = r->next) {
        count++;
    }
    size_t *offsets = NEW(image->arena, size_t, count);
    size_t j = 0;
    for (const Relocation *r = first; r; r = r->next) {
        offsets[j++] = data + r->offset;
    }
    if (count) {
        qsort(offsets, count, sizeof(size_t), by_offset);
    }
    return (Offsets){offsets, count};
}

size_t emit_data(const Checked *checked, Buffer *image, uint64_t base) {
    const size_t start = align_up(image->length, 8);
    repeat(image, 0, start - image->length);
    append(image, (Text){checked->constants.data, checked->constants.length});
    for (const Relocation *r = checked->relocations; r; r = r->next) {
        patch(image, start + r->offset, base + start + r->target, 8);
    }
    return start;
}

void patch_tables(Buffer *image, const Checked *checked, size_t data, const size_t *entries,
                  const bool *reachable) {
    // Table-relative offsets survive relocation of the whole image.
    for (const VTable *t = checked->tables; t; t = t->next) {
        const size_t base = data + t->offset;
        for (size_t k = first_method(checked); k < t->count; k++) {
            const Function *f = t->methods[k];
            if (f && f->index < checked->count && reachable[f->index]) {
                patch(image, base + k * 8, entries[f->index] - base, 8);
            }
        }
    }
}
const Function *language_function(const Checked *checked, Lang item) {
    const Item *decl = checked->lang.items[item];
    return decl ? decl->value.function : NULL;
}
static Lang runtime_item(Intrinsic op) {
    switch (op) {
    case LOCK:
        return LI_RUNTIME_LOCK;
    case UNLOCK:
        return LI_RUNTIME_UNLOCK;
    case HEAP_ALLOC:
        return LI_RUNTIME_ALLOC;
    case HEAP_FREE:
        return LI_RUNTIME_FREE;
    case COPY_BYTES:
        return LI_RUNTIME_COPY;
    case START_THREAD:
        return LI_RUNTIME_START_THREAD;
    case CLONE:
    case THREAD_ENTRY:
        return LI_RUNTIME_THREAD;
    case CLONE_CHILD:
        return LI_RUNTIME_CHILD;
    case PANIC_TEXT:
        return LI_RUNTIME_PANIC;
    default:
        return LI_NONE;
    }
}
const Function *runtime_function(const Checked *checked, Intrinsic op) {
    return language_function(checked, runtime_item(op));
}
static const bool *reachable_functions(const Checked *checked) {
    Arena *arena = checked->program->arena;
    bool *seen = NEW(arena, bool, checked->count);
    memset(seen, 0, checked->count * sizeof(*seen));
    const Function **queue = (const Function **)NEW(arena, const Function *, checked->count);
    size_t count = 1;
    queue[0] = checked->entry;
    seen[checked->entry->index] = true;
    const Lang roots[] = {LI_RUNTIME_START, LI_RUNTIME_PANIC_LOCK};
    for (size_t j = 0; j < sizeof(roots) / sizeof(*roots); j++) {
        const Function *root = language_function(checked, roots[j]);
        if (root && root->index < checked->count && !seen[root->index]) {
            queue[count++] = root;
            seen[root->index] = true;
        }
    }
    for (size_t i = 0; i < count; ++i) {
        const Intrinsic op_kind = queue[i]->intrinsic;
        if (runtime_item(op_kind) != LI_NONE) {
            const Function *runtime = runtime_function(checked, op_kind);
            if (!runtime || runtime->index >= checked->count) {
                Buffer *error = &checked->program->diagnostics;
                write_string(error, "error: an executable's `");
                write_string(error, queue[i]->name);
                write_string(
                    error,
                    "` calls a function of the standard library, which no package declares\n");
                return NULL;
            }
            if (!seen[runtime->index]) {
                queue[count++] = runtime;
                seen[runtime->index] = true;
            }
        }
        const Mir *mir = queue[i]->mir;
        if (mir && mir->frame_size >= (size_t)16 * 1024 * 1024) {
            Buffer *error = &checked->program->diagnostics;
            write_string(error, "error: `");
            write_string(error, queue[i]->qualified);
            write_string(error, "` holds 16 MiB of locals or more\n");
            return NULL;
        }
        for (const BasicBlock *b = mir ? mir->blocks : NULL; b; b = b->next) {
            for (const Instruction *op = b->first; op; op = op->next) {
                if (!op->table && (!op->callee || op->method_slot)) {
                    continue;
                }
                size_t end = op->table ? op->table->count : 1;
                for (size_t k = op->table ? first_method(checked) : 0; k < end; k++) {
                    const Function *called = op->table ? op->table->methods[k] : op->callee;
                    if (!called || called->index >= checked->count ||
                        (called->body && !called->mir)) {
                        Buffer *error = &checked->program->diagnostics;
                        write_string(error, "error: `");
                        write_string(error, queue[i]->qualified);
                        write_string(error, "` calls a function with no generated body");
                        if (called && called->qualified) {
                            write_string(error, ": `");
                            write_string(error, called->qualified);
                            write_string(error, "`");
                        }
                        repeat(error, '\n', 1);
                        return NULL;
                    }
                    if (!seen[called->index]) {
                        assert(count < checked->count);
                        seen[called->index] = true;
                        queue[count++] = called;
                    }
                }
            }
        }
    }
    return seen;
}

bool executable(const Checked *checked, Buffer *image) {
    Program *p = checked->program;
    const Target t = p->target;
    Buffer *error = &p->diagnostics;
    const bool *reachable = reachable_functions(checked);
    if (!reachable) {
        return false;
    }
    if ((t.os == OS_MACOS && t.arch != ARCH_AARCH64) ||
        (t.os == OS_WINDOWS && t.arch != ARCH_X86_64)) {
        write_string(error, "error: no code is generated for `");
        write_string(error, target_arch_name(t.arch));
        write_string(error, "-");
        write_string(error, target_os_name(t.os));
        write_string(error, "` yet\n");
        return false;
    }
    for (const Function *f = checked->functions; f; f = f->next) {
        if (reachable[f->index] && !f->mir &&
            (f->intrinsic == NO_INTRINSIC || t.arch != ARCH_X86_64 || t.os != OS_LINUX)) {
            write_string(error, "error: an external function names its library on Linux, as "
                                "`extern \"libc.so.6\"`, and `");
            write_string(error, f->name);
            write_string(error, "` names none\n");
            return false;
        }
    }
    if (t.os != OS_LINUX) {
        if (t.os == OS_WINDOWS ? pe_executable(checked, reachable, image)
                               : macho_executable(checked, reachable, image)) {
            return true;
        }
        write_string(error, "error: the executable is too large\n");
        return false;
    }
    elf(image, t.arch);
    const size_t data = emit_data(checked, image, ELF_BASE);
    repeat(image, 0, align_up(image->length, 4) - image->length);
    patch(image, 24, ELF_BASE + image->length, 8);
    bool ok = false;
    if (t.arch == ARCH_X86_64) {
        Emitter e = {.code = image, .data = data};
        ok = x86_code(&e, checked, reachable);
    } else {
        Arm a = {.code = image, .data = data, .os = OS_LINUX};
        ok = arm_code(&a, checked, reachable) && arm_finish(&a, checked, reachable);
    }
    if (!ok) {
        if (error->length) {
            return false;
        }
        write_string(error, "error: the executable is too large\n");
        return false;
    }
    patch(image, 64 + 32, image->length, 8);
    patch(image, 64 + 40, image->length, 8);
    const size_t state = ELF_BASE + align_up(image->length, SEGMENT_ALIGN);
    patch(image, 64 + 56 + 16, state, 8);
    patch(image, 64 + 56 + 24, state, 8);
    return true;
}
