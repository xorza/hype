#include "elf.h"
#include "arm.h"
#include "base/bytes.h"
#include "data.h"
#include "elf_dynamic.h"
#include "image.h"
#include "imports.h"
#include "sema/program/checked.h"
#include "sema/types/layout.h"
#include "source/text.h"
#include "target/platform.h"
#include "x86.h"
#include <assert.h>
#include <string.h>

enum {
    HEADER = 64,
    PROGRAM = 56,
    SECTION = 64,
    PAGE = 4096,
    PT_LOAD = 1,
    PT_DYNAMIC = 2,
    PT_INTERP = 3,
    PT_PHDR = 6,
    PT_GNU_STACK = 0x6474e551,
    PT_GNU_RELRO = 0x6474e552
};
typedef struct {
    size_t data_base, code_base;
    size_t headers, data, text, end, state;
    ElfSections sections;
    Dynamic dynamic;
} Elf;
size_t elf_section(ElfSections *sections, ElfSection section) {
    const size_t index = sections->count++;
    assert(index < sizeof(sections->items) / sizeof(*sections->items));
    sections->items[index] = section;
    return index;
}
size_t elf_name(Buffer *out, const char *name) {
    const size_t at = out->length;
    append(out, (Text){.data = name, .length = strlen(name) + 1});
    return at;
}
void elf_align(Buffer *out, size_t multiple) {
    repeat(out, 0, align_up(out->length, multiple) - out->length);
}
typedef struct {
    unsigned type, flags;
    size_t start, address, length, memory, alignment;
} Segment;
static void segment(Buffer *image, size_t index, Segment s) {
    const size_t at = HEADER + PROGRAM * index;
    patch(image, at, s.type, 4);
    patch(image, at + 4, s.flags, 4);
    patch(image, at + 8, s.start, 8);
    patch(image, at + 16, s.address, 8);
    patch(image, at + 24, s.address, 8);
    patch(image, at + 32, s.length, 8);
    patch(image, at + 40, s.memory, 8);
    patch(image, at + 48, s.alignment, 8);
}

static size_t segment_count(bool dynamic) {
    return dynamic ? 10U : 5U;
}
static void header(Buffer *image, const Elf *elf, Arch arch) {
    const size_t count = segment_count(elf->dynamic.loader != 0);
    memcpy(image->data, "\177ELF\2\1\1", 7);
    patch(image, 16, 3, 2);
    patch(image, 18, arch == ARCH_X86_64 ? 62U : 183U, 2);
    patch(image, 20, 1, 4);
    patch(image, 24, elf->code_base + elf->text, 8);
    patch(image, 32, HEADER, 8);
    patch(image, 52, HEADER, 2);
    patch(image, 54, PROGRAM, 2);
    patch(image, 56, count, 2);
    patch(image, 58, SECTION, 2);
    size_t i = 0;
    const Dynamic *d = &elf->dynamic;
    if (d->loader) {
        segment(image, i++,
                (Segment){.type = PT_PHDR,
                          .flags = 4,
                          .start = HEADER,
                          .address = HEADER,
                          .length = PROGRAM * count,
                          .memory = PROGRAM * count,
                          .alignment = 8});
        segment(image, i++,
                (Segment){.type = PT_INTERP,
                          .flags = 4,
                          .start = d->loader,
                          .address = d->loader,
                          .length = d->loader_size,
                          .memory = d->loader_size,
                          .alignment = 1});
    }
    segment(image, i++,
            (Segment){.type = PT_LOAD,
                      .flags = 4,
                      .start = 0,
                      .address = 0,
                      .length = elf->headers,
                      .memory = elf->headers,
                      .alignment = SEGMENT_ALIGN});
    if (d->loader) {
        const size_t start = ELF_TABLE_BASE + d->entries;
        const size_t memory = align_up(d->end, SEGMENT_ALIGN) - d->entries;
        Segment mapped = {.type = PT_LOAD,
                          .flags = 6,
                          .start = d->entries,
                          .address = start,
                          .length = d->end - d->entries,
                          .memory = memory,
                          .alignment = SEGMENT_ALIGN};
        segment(image, i++, mapped);
        segment(image, i++,
                (Segment){.type = PT_DYNAMIC,
                          .flags = 6,
                          .start = d->entries,
                          .address = start,
                          .length = d->entries_size,
                          .memory = d->entries_size,
                          .alignment = 8});
        mapped.type = PT_GNU_RELRO;
        mapped.flags = 4;
        mapped.alignment = 1;
        segment(image, i++, mapped);
    }
    const size_t constants = elf->text - elf->data;
    segment(image, i++,
            (Segment){.type = PT_LOAD,
                      .flags = 4,
                      .start = elf->data,
                      .address = elf->data_base + elf->data,
                      .length = constants,
                      .memory = constants,
                      .alignment = SEGMENT_ALIGN});
    const size_t code = elf->end - elf->text;
    segment(image, i++,
            (Segment){.type = PT_LOAD,
                      .flags = 5,
                      .start = elf->text,
                      .address = elf->code_base + elf->text,
                      .length = code,
                      .memory = code,
                      .alignment = SEGMENT_ALIGN});
    segment(image, i++,
            (Segment){.type = PT_LOAD,
                      .flags = 6,
                      .start = 0,
                      .address = elf->code_base + elf->state,
                      .length = 0,
                      .memory = STATE_SIZE,
                      .alignment = SEGMENT_ALIGN});
    segment(image, i++, (Segment){.type = PT_GNU_STACK, .flags = 6, .alignment = 16});
    assert(i == count);
}

// ELF RELR, read by the program itself. Even words give one address, odd words
// select from the following 63 slots. The loader only relocates imports.
static size_t moved_data(Buffer *image, Elf *elf, const ImageData *values) {
    const Offsets offsets = relocation_offsets(image, data_relocations(values), 0);
    if (!offsets.count) {
        return 0;
    }
    elf_align(image, 8);
    const size_t table = image->length;
    little(image, table, 8);
    little(image, 0, 8);
    little(image, plain_offset(values), 8);
    little(image, 0, 8);
    const size_t start = image->length;
    const size_t bitmap_span = (sizeof(uint64_t) * 8 - 1) * 8;
    for (size_t i = 0; i < offsets.count;) {
        const size_t first = offsets.items[i++];
        assert(first % 8 == 0);
        little(image, first, 8);
        size_t next = first + 8;
        while (i < offsets.count && offsets.items[i] - next < bitmap_span) {
            uint64_t bits = 1;
            do {
                const size_t slot = (offsets.items[i++] - next) / 8;
                bits |= UINT64_C(2) << slot;
            } while (i < offsets.count && offsets.items[i] - next < bitmap_span);
            little(image, bits, 8);
            next += bitmap_span;
        }
    }
    patch(image, table + 24, (image->length - start) / 8, 8);
    elf_section(&elf->sections, (ElfSection){.name = ".relr.dyn",
                                             .type = 19,
                                             .flags = 2,
                                             .address = start,
                                             .start = start,
                                             .size = image->length - start,
                                             .alignment = 8,
                                             .entry_size = 8});
    return table;
}

static void relocate_table(Buffer *image, const Elf *elf, size_t table) {
    const size_t base = elf->data_base + elf->data;
    patch(image, table + 8, base, 8);
    const unsigned char *data = (const unsigned char *)image->data;
    const size_t count = (size_t)read_bits(data + table + 24, 8);
    for (size_t i = 0; i < count; ++i) {
        const size_t at = table + 32 + 8 * i;
        const uint64_t word = read_bits(data + at, 8);
        if (!(word & 1U)) {
            patch(image, at, word + base, 8);
        }
    }
}

static void write_sections(Buffer *image, ElfSections *sections) {
    const size_t start = image->length;
    const size_t names = elf_section(
        sections, (ElfSection){.name = ".shstrtab", .type = 3, .start = start, .alignment = 1});
    repeat(image, 0, 1);
    for (size_t i = 1; i < sections->count; ++i) {
        elf_name(image, sections->items[i].name);
    }
    sections->items[names].size = image->length - start;
    elf_align(image, 8);
    patch(image, 40, image->length, 8);
    patch(image, 60, sections->count, 2);
    patch(image, 62, names, 2);
    repeat(image, 0, SECTION);
    size_t offset = 1;
    for (size_t i = 1; i < sections->count; ++i) {
        const ElfSection *s = &sections->items[i];
        little(image, offset, 4);
        little(image, s->type, 4);
        little(image, s->flags, 8);
        little(image, s->address, 8);
        little(image, s->start, 8);
        little(image, s->size, 8);
        little(image, s->link, 4);
        little(image, s->info, 4);
        little(image, s->alignment, 8);
        little(image, s->entry_size, 8);
        offset += strlen(s->name) + 1;
    }
}
// The place of the state follows from the length of the code.
static bool write_code(Buffer *image, Elf *elf, const Link *link, Sites sites) {
    const Checked *checked = link->checked;
    const bool *reachable = link->reachable;
    const size_t *entries = NULL;
    if (checked->program->target.arch == ARCH_X86_64) {
        Emitter e = {
            .code = image, .values = link->values, .imports = &link->imports, .sites = sites};
        if (!x86_code(&e, checked, reachable)) {
            return false;
        }
        elf->state = e.sites.state = align_up(image->length, SEGMENT_ALIGN);
        x86_finish(&e);
        entries = e.entries;
    } else {
        Arm a = {.code = image,
                 .values = link->values,
                 .imports = &link->imports,
                 .sites = sites,
                 .os = OS_LINUX};
        if (!arm_code(&a, checked, reachable)) {
            return false;
        }
        elf->state = a.sites.state = align_up(image->length, SEGMENT_ALIGN);
        if (!arm_finish(&a)) {
            return false;
        }
        entries = a.entries;
    }
    patch_tables(image, link->values, elf->data, sites.data, entries);
    return true;
}

bool elf_executable(const Link *link, Buffer *image) {
    const bool dynamic = link->imports.count != 0;
    const Target target = link->checked->program->target;
    const ImageData *values = link->values;
    Elf elf = {.sections = {.count = 1}, .data_base = dynamic ? 2 * SEGMENT_ALIGN : SEGMENT_ALIGN};
    elf.code_base = elf.data_base + SEGMENT_ALIGN;
    repeat(image, 0, HEADER + PROGRAM * segment_count(dynamic));
    if (dynamic) {
        elf.dynamic = elf_tables(image, target, &link->imports, &elf.sections);
    }
    const size_t moved = moved_data(image, &elf, values);
    Sites sites = {.state = UNPLACED,
                   .moved = moved ? moved - elf.code_base : UNPLACED,
                   .imports = unplaced(image->arena, link->imports.count)};
    elf.headers = image->length;
    if (dynamic) {
        elf_align(image, PAGE);
        elf_imports(image, &elf.dynamic, &link->imports, &elf.sections);
        for (size_t i = 0; i < link->imports.count; ++i) {
            sites.imports[i] = ELF_TABLE_BASE + elf.dynamic.slots + i * 8 - elf.code_base;
        }
    }
    elf_align(image, PAGE);
    elf.data = emit_data(values, image, elf.data_base);
    sites.data = elf.data_base + elf.data - elf.code_base;
    if (moved) {
        relocate_table(image, &elf, moved);
    }
    const size_t plain = elf.data + plain_offset(values);
    if (plain != elf.data) {
        elf_section(&elf.sections, (ElfSection){.name = ".data.rel.ro",
                                                .type = 1,
                                                .flags = 2,
                                                .address = elf.data_base + elf.data,
                                                .start = elf.data,
                                                .size = plain - elf.data,
                                                .alignment = 8});
    }
    if (image->length == elf.data) {
        repeat(image, 0, 1);
    }
    elf_align(image, 4);
    elf.text = image->length;
    elf_section(&elf.sections, (ElfSection){.name = ".rodata",
                                            .type = 1,
                                            .flags = 2,
                                            .address = elf.data_base + plain,
                                            .start = plain,
                                            .size = elf.text - plain,
                                            .alignment = 1});
    if (!write_code(image, &elf, link, sites)) {
        return false;
    }
    elf.end = image->length;
    elf_section(&elf.sections, (ElfSection){.name = ".text",
                                            .type = 1,
                                            .flags = 6,
                                            .address = elf.code_base + elf.text,
                                            .start = elf.text,
                                            .size = elf.end - elf.text,
                                            .alignment = 4});
    elf_section(&elf.sections, (ElfSection){.name = ".bss",
                                            .type = 8,
                                            .flags = 3,
                                            .address = elf.code_base + elf.state,
                                            .start = elf.end,
                                            .size = STATE_SIZE,
                                            .alignment = 8});
    header(image, &elf, target.arch);
    write_sections(image, &elf.sections);
    return image->length <= INT32_MAX;
}
