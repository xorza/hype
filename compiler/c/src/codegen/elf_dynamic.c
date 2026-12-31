#include "elf_dynamic.h"
#include "base/arena.h"
#include "elf.h"
#include "image.h"
#include "imports.h"
#include "source/text.h"
#include "target/platform.h"
#include <string.h>

enum { ENTRY_SIZE = 16, RELOCATION_SIZE = 24 };
static const char *interpreter(Target target) {
    if (target.libc == MUSL) {
        return target.arch == ARCH_X86_64 ? "/lib/ld-musl-x86_64.so.1"
                                          : "/lib/ld-musl-aarch64.so.1";
    }
    return target.arch == ARCH_X86_64 ? "/lib64/ld-linux-x86-64.so.2"
                                      : "/lib/ld-linux-aarch64.so.1";
}

static size_t search_order(Buffer *names, Target target, const Imports *api, size_t *libraries) {
    static const char *const last[] = {"libpthread.so.0", "libc.so.6"};
    size_t count = 0;
    Text *folders = NEW(names->arena, Text, api->library_count);
    size_t folder_count = 0;
    for (size_t i = 0; i < api->library_count; ++i) {
        const char *library = api->libraries[i];
        if (!strcmp(library, last[0]) || !strcmp(library, last[1])) {
            continue;
        }
        const char *file = library_file(target, library);
        libraries[count++] = elf_name(names, file);
        if (file != library) {
            const Text folder = {.data = library, .length = (size_t)(file - library) - 1};
            size_t j = 0;
            while (j < folder_count && !same_text(folders[j], folder)) {
                ++j;
            }
            if (j == folder_count) {
                folders[folder_count++] = folder;
            }
        }
    }
    for (size_t j = 0; j < sizeof(last) / sizeof(*last); ++j) {
        for (size_t i = 0; i < api->library_count; ++i) {
            if (!strcmp(api->libraries[i], last[j])) {
                libraries[count++] = elf_name(names, last[j]);
                break;
            }
        }
    }
    if (!folder_count) {
        return 0;
    }
    const size_t start = names->length;
    for (size_t i = 0; i < folder_count; ++i) {
        if (i) {
            repeat(names, ':', 1);
        }
        append(names, folders[i]);
    }
    repeat(names, 0, 1);
    return start;
}

Dynamic elf_tables(Buffer *image, Target target, const Imports *api, ElfSections *sections) {
    Dynamic d = {.libraries = NEW(image->arena, size_t, api->library_count)};
    d.loader = elf_name(image, interpreter(target));
    d.loader_size = image->length - d.loader;
    elf_section(sections, (ElfSection){.name = ".interp",
                                       .type = 1,
                                       .flags = 2,
                                       .address = d.loader,
                                       .start = d.loader,
                                       .size = d.loader_size,
                                       .alignment = 1});
    Buffer names = {.arena = image->arena};
    repeat(&names, 0, 1);
    elf_align(image, 8);
    d.symbols = image->length;
    repeat(image, 0, ELF_SYMBOL_SIZE);
    for (size_t i = 0; i < api->count; ++i) {
        little(image, elf_name(&names, api->names[i]), 4);
        little(image, 0x12, 4);
        repeat(image, 0, 16);
    }
    d.hash = image->length;
    // No definitions are exported, so no symbol belongs to a bucket.
    little(image, 1, 4);
    little(image, 1 + api->count, 4);
    repeat(image, 0, (2 + api->count) * 4);
    d.runpath = search_order(&names, target, api, d.libraries);
    d.names = image->length;
    d.names_size = names.length;
    append(image, (Text){.data = names.data, .length = names.length});
    d.strings = elf_section(sections, (ElfSection){.name = ".dynstr",
                                                   .type = 3,
                                                   .flags = 2,
                                                   .address = d.names,
                                                   .start = d.names,
                                                   .size = d.names_size,
                                                   .alignment = 1});
    const size_t symbols = elf_section(sections, (ElfSection){.name = ".dynsym",
                                                              .type = 11,
                                                              .flags = 2,
                                                              .address = d.symbols,
                                                              .start = d.symbols,
                                                              .size = d.hash - d.symbols,
                                                              .alignment = 8,
                                                              .link = d.strings,
                                                              .info = 1,
                                                              .entry_size = ELF_SYMBOL_SIZE});
    elf_section(sections, (ElfSection){.name = ".hash",
                                       .type = 5,
                                       .flags = 2,
                                       .address = d.hash,
                                       .start = d.hash,
                                       .size = d.names - d.hash,
                                       .alignment = 4,
                                       .link = symbols,
                                       .entry_size = 4});
    elf_align(image, 8);
    d.relocations = image->length;
    const unsigned kind = target.arch == ARCH_X86_64 ? 6U : 1025U;
    for (size_t j = 0; j < api->count; ++j) {
        little(image, 0, 8);
        little(image, kind, 4);
        little(image, j + 1, 4);
        little(image, 0, 8);
    }
    elf_section(sections, (ElfSection){.name = ".rela.dyn",
                                       .type = 4,
                                       .flags = 2,
                                       .address = d.relocations,
                                       .start = d.relocations,
                                       .size = image->length - d.relocations,
                                       .alignment = 8,
                                       .link = symbols,
                                       .entry_size = RELOCATION_SIZE});
    return d;
}

static void entry(Buffer *image, size_t tag, size_t value) {
    little(image, tag, 8);
    little(image, value, 8);
}
void elf_imports(Buffer *image, Dynamic *d, const Imports *api, ElfSections *sections) {
    d->entries = image->length;
    for (size_t j = 0; j < api->library_count; ++j) {
        entry(image, 1, d->libraries[j]);
    }
    if (d->runpath) {
        entry(image, 29, d->runpath);
    }
    entry(image, 4, d->hash);
    entry(image, 5, d->names);
    entry(image, 6, d->symbols);
    entry(image, 7, d->relocations);
    entry(image, 8, RELOCATION_SIZE * api->count);
    entry(image, 9, RELOCATION_SIZE);
    entry(image, 10, d->names_size);
    entry(image, 11, ELF_SYMBOL_SIZE);
    entry(image, 21, 0);
    entry(image, 0x6ffffffb, 0x08000000);
    entry(image, 0, 0);
    d->entries_size = image->length - d->entries;
    d->slots = image->length;
    for (size_t j = 0; j < api->count; ++j) {
        patch(image, d->relocations + RELOCATION_SIZE * j, ELF_TABLE_BASE + image->length, 8);
        little(image, 0, 8);
    }
    d->end = image->length;
    elf_section(sections, (ElfSection){.name = ".dynamic",
                                       .type = 6,
                                       .flags = 3,
                                       .address = ELF_TABLE_BASE + d->entries,
                                       .start = d->entries,
                                       .size = d->entries_size,
                                       .alignment = 8,
                                       .link = d->strings,
                                       .entry_size = ENTRY_SIZE});
    elf_section(sections, (ElfSection){.name = ".got",
                                       .type = 1,
                                       .flags = 3,
                                       .address = ELF_TABLE_BASE + d->slots,
                                       .start = d->slots,
                                       .size = d->end - d->slots,
                                       .alignment = 8});
}
