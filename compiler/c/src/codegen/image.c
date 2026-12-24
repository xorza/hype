#include "image.h"
#include <assert.h>
#include <string.h>

void patch(Buffer *out, size_t at, uint64_t value, size_t bytes) {
    assert(bytes <= sizeof(value));
    assert(at + bytes <= out->length);
    unsigned char *data = (unsigned char *)out->data + at;
    for (size_t i = 0; i < bytes; i++) {
        data[i] = (unsigned char)(value & 255U);
        value >>= 8U;
    }
}
void little(Buffer *out, uint64_t value, size_t bytes) {
    const size_t at = out->length;
    repeat(out, 0, bytes);
    patch(out, at, value, bytes);
}

static void elf(Buffer *out, Arch arch) {
    enum { BASE = 0x400000, HEADER = 64, PROGRAM = 56, ENTRY = HEADER + 2 * PROGRAM };
    append(out, (Text){"\177ELF\2\1\1", 7});
    repeat(out, 0, 9);
    little(out, 2, 2);
    little(out, arch == ARCH_X86_64 ? 62U : 183U, 2);
    little(out, 1, 4);
    little(out, BASE + ENTRY, 8);
    little(out, HEADER, 8);
    repeat(out, 0, 12);
    little(out, HEADER, 2);
    little(out, PROGRAM, 2);
    little(out, 2, 2);
    repeat(out, 0, 6);
    assert(out->length == HEADER);
    little(out, 1, 4);
    little(out, 5, 4);
    little(out, 0, 8);
    little(out, BASE, 8);
    little(out, BASE, 8);
    repeat(out, 0, 16);
    little(out, 65536, 8);
    little(out, 0x6474e551, 4);
    little(out, 6, 4);
    repeat(out, 0, PROGRAM - 8);
    assert(out->length == ENTRY);
}

static const bool *reachable_functions(const Checked *checked) {
    Arena *arena = checked->program->arena;
    bool *seen = NEW(arena, bool, checked->count);
    memset(seen, 0, checked->count * sizeof(*seen));
    const Function **queue = (const Function **)NEW(arena, const Function *, checked->count);
    size_t count = 1;
    queue[0] = checked->entry;
    seen[checked->entry->index] = true;
    for (size_t i = 0; i < count; ++i) {
        const Mir *mir = queue[i]->mir;
        for (const BasicBlock *b = mir ? mir->blocks : NULL; b; b = b->next) {
            const Function *called = b->last->callee;
            if (called && !seen[called->index]) {
                assert(count < checked->count);
                seen[called->index] = true;
                queue[count++] = called;
            }
        }
    }
    return seen;
}

bool executable(const Checked *checked, Buffer *image) {
    Program *p = checked->program;
    const Target t = p->target;
    Buffer *error = &p->diagnostics;
    if (t.os != OS_LINUX || t.arch != ARCH_X86_64) {
        write_string(error, "error: no code is generated for `");
        write_string(error, target_arch_name(t.arch));
        write_string(error, "-");
        write_string(error, target_os_name(t.os));
        write_string(error, "` yet\n");
        return false;
    }
    const bool *reachable = reachable_functions(checked);
    for (const Function *f = checked->functions; f; f = f->next) {
        if (reachable[f->index] && !f->body) {
            write_string(error, "error: an external function names its library on Linux, as "
                                "`extern \"libc.so.6\"`, and `");
            write_string(error, f->name);
            write_string(error, "` names none\n");
            return false;
        }
    }
    elf(image, t.arch);
    if (!x86_linux(checked, reachable, image)) {
        write_string(error, "error: the executable is too large\n");
        return false;
    }
    patch(image, 64 + 32, image->length, 8);
    patch(image, 64 + 40, image->length, 8);
    return true;
}
