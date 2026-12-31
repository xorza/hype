#pragma once
#include "codegen/image.h"
#include "source/text.h"

enum { ELF_SYMBOL_SIZE = 24, ELF_TABLE_BASE = SEGMENT_ALIGN };
typedef struct {
    const char *name;
    uint32_t type, flags;
    size_t address, start, size, alignment;
    size_t link, info, entry_size;
} ElfSection;
typedef struct {
    ElfSection items[18];
    size_t count;
} ElfSections;

typedef struct {
    size_t loader, loader_size, names, names_size, symbols, hash, relocations;
    size_t entries, entries_size, slots, end;
    size_t *libraries, runpath, strings;
} Dynamic;
size_t elf_section(ElfSections *sections, ElfSection section);
size_t elf_name(Buffer *out, const char *name);
void elf_align(Buffer *out, size_t multiple);

bool elf_executable(const Link *link, Buffer *image);
