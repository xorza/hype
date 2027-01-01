#include "image.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "data.h"
#include "elf.h"
#include "imports.h"
#include "macho.h"
#include "manifest/manifest.h"
#include "pe.h"
#include "reach.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "source/text.h"
#include "target/platform.h"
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
    return (Offsets){.items = offsets, .count = count};
}

const Function *language_function(const Checked *checked, Lang item) {
    const Item *decl = checked->lang.items[item];
    // It may have been read for the tests of a package alone.
    const bool held =
        decl && (checked->entry_holds_std || decl->module->scope->package->library != LIBRARY_STD);
    return held ? decl->value.function : NULL;
}
size_t *unplaced(Arena *arena, size_t count) {
    size_t *places = NEW(arena, size_t, count);
    for (size_t i = 0; i < count; ++i) {
        places[i] = UNPLACED;
    }
    return places;
}
// In every build: an address made of a place that was never set is a wrong program that runs.
size_t placed(size_t at) {
    if (at == UNPLACED) {
        abort();
    }
    return at;
}
bool executable(const Checked *checked, Buffer *image) {
    Program *p = checked->program;
    const Target t = p->target;
    Buffer *error = &p->diagnostics;
    Reached reached = {.seen = NEW(p->arena, bool, checked->count),
                       .queue = (const Function **)NEW(p->arena, const Function *, checked->count)};
    if (!reachable_functions(checked, &reached, STANDALONE)) {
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
    if (t.os == OS_LINUX) {
        for (size_t i = 0; i < reached.count; ++i) {
            if (external_function(reached.queue[i])) {
                if (!reachable_functions(checked, &reached, LINKED)) {
                    return false;
                }
                break;
            }
        }
    }
    Link link = {.checked = checked, .reachable = reached.seen};
    if (!system_imports(checked, &reached, &link.imports)) {
        return false;
    }
    link.values = link_data(checked, reached.seen);
    bool ok = false;
    switch (t.os) {
    case OS_WINDOWS:
        ok = pe_executable(&link, image);
        break;
    case OS_MACOS:
        ok = macho_executable(&link, image);
        break;
    case OS_LINUX:
        ok = elf_executable(&link, image);
        break;
    }
    if (!ok && !error->length) {
        write_string(error, "error: the program is too large for one executable\n");
    }
    return ok;
}
