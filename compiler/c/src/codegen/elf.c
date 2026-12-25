#include "arm.h"
#include "image.h"
#include <assert.h>
#include <string.h>

// A separate mapping for each set of permissions. File offsets and addresses agree
// modulo the largest page either target uses, without page padding in the file.
enum {
    HEADER = 64,
    PROGRAM = 56,
    LOADS = 4,
    SECTION = 64,
    SYMBOL = 24,
    DATA_BASE = 0x400000,
    TEXT_BASE = DATA_BASE + SEGMENT_ALIGN,
    TEXT = 1,
    RELOCATED,
    RODATA,
    STATE,
    SYMBOLS,
    STRINGS,
    NAMES,
    SECTION_COUNT
};
typedef struct {
    size_t data, text, end, state, plain;
    const size_t *entries;
} Elf;
typedef struct {
    const char *name;
    unsigned type, flags;
    size_t address, start, size, alignment;
} Section;
static void load_segment(Buffer *image, size_t index, unsigned flags, size_t start, size_t length,
                         size_t address, size_t memory) {
    const size_t at = HEADER + PROGRAM * index;
    patch(image, at, 1, 4);
    patch(image, at + 4, flags, 4);
    patch(image, at + 8, start, 8);
    patch(image, at + 16, address, 8);
    patch(image, at + 24, address, 8);
    patch(image, at + 32, length, 8);
    patch(image, at + 40, memory, 8);
    patch(image, at + 48, SEGMENT_ALIGN, 8);
}
static void header(Buffer *image, const Elf *elf, Arch arch) {
    memcpy(image->data, "\177ELF\2\1\1", 7);
    patch(image, 16, 2, 2);
    patch(image, 18, arch == ARCH_X86_64 ? 62U : 183U, 2);
    patch(image, 20, 1, 4);
    patch(image, 24, TEXT_BASE + elf->text, 8);
    patch(image, 32, HEADER, 8);
    patch(image, 52, HEADER, 2);
    patch(image, 54, PROGRAM, 2);
    patch(image, 56, LOADS, 2);
    patch(image, 58, SECTION, 2);
    patch(image, 60, SECTION_COUNT, 2);
    patch(image, 62, NAMES, 2);
    load_segment(image, 0, 4, 0, elf->text, DATA_BASE, elf->text);
    const size_t size = elf->end - elf->text;
    load_segment(image, 1, 5, elf->text, size, TEXT_BASE + elf->text, size);
    load_segment(image, 2, 6, 0, 0, TEXT_BASE + elf->state, STATE_SIZE);
    const size_t stack = HEADER + 3 * PROGRAM;
    patch(image, stack, 0x6474e551, 4);
    patch(image, stack + 4, 6, 4);
}
static void symbol(Buffer *image, Buffer *strings, const char *name, size_t entry) {
    little(image, strings->length, 4);
    little(image, 0x12, 1);
    little(image, 0, 1);
    little(image, TEXT, 2);
    little(image, TEXT_BASE + entry, 8);
    little(image, 0, 8);
    append(strings, (Text){name, strlen(name) + 1});
}
static void write_sections(Buffer *image, const Elf *elf, const Checked *checked,
                           const bool *reachable) {
    repeat(image, 0, align_up(image->length, 8) - image->length);
    const size_t symbols = image->length;
    Buffer strings = {.arena = image->arena};
    repeat(&strings, 0, 1);
    repeat(image, 0, SYMBOL);
    symbol(image, &strings, "_start", elf->text);
    size_t previous = elf->text;
    for (const Function *f = checked->functions; f; f = f->next) {
        if (reachable[f->index]) {
            const size_t entry = elf->entries[f->index];
            assert(entry >= previous);
            patch(image, image->length - 8, entry - previous, 8);
            symbol(image, &strings, f->qualified, entry);
            previous = entry;
        }
    }
    patch(image, image->length - 8, elf->end - previous, 8);
    const size_t names = image->length;
    append(image, (Text){strings.data, strings.length});
    Section sections[SECTION_COUNT] = {
        [TEXT] = {".text", 1, 6, TEXT_BASE + elf->text, elf->text, elf->end - elf->text, 4},
        [RELOCATED] = {".data.rel.ro", 1, 2, DATA_BASE + elf->data, elf->data,
                       elf->plain - elf->data, 8},
        [RODATA] = {".rodata", 1, 2, DATA_BASE + elf->plain, elf->plain, elf->text - elf->plain, 1},
        [STATE] = {".bss", 8, 3, TEXT_BASE + elf->state, symbols, STATE_SIZE, 8},
        [SYMBOLS] = {".symtab", 2, 0, 0, symbols, names - symbols, 8},
        [STRINGS] = {".strtab", 3, 0, 0, names, strings.length, 1},
        [NAMES] = {".shstrtab", 3, 0, 0, image->length, 0, 1}};
    size_t offsets[SECTION_COUNT] = {0};
    repeat(image, 0, 1);
    for (size_t i = 1; i < SECTION_COUNT; i++) {
        offsets[i] = image->length - sections[NAMES].start;
        const char *name = sections[i].name;
        append(image, (Text){name, strlen(name) + 1});
    }
    sections[NAMES].size = image->length - sections[NAMES].start;
    repeat(image, 0, align_up(image->length, 8) - image->length);
    patch(image, 40, image->length, 8);
    repeat(image, 0, SECTION);
    for (size_t i = 1; i < SECTION_COUNT; i++) {
        const Section *s = &sections[i];
        little(image, offsets[i], 4);
        little(image, s->type, 4);
        little(image, s->flags, 8);
        little(image, s->address, 8);
        little(image, s->start, 8);
        little(image, s->size, 8);
        little(image, i == SYMBOLS ? STRINGS : 0, 4);
        little(image, i == SYMBOLS ? 1 : 0, 4);
        little(image, s->alignment, 8);
        little(image, i == SYMBOLS ? SYMBOL : 0, 8);
    }
}
bool elf_executable(const Checked *checked, const bool *reachable, const ImageData *values,
                    Buffer *image) {
    repeat(image, 0, HEADER + LOADS * PROGRAM);
    const size_t data = emit_data(values, image, DATA_BASE);
    repeat(image, 0, align_up(image->length, 4) - image->length);
    Elf elf = {.data = data, .plain = data + plain_offset(values), .text = image->length};
    const Arch arch = checked->program->target.arch;
    if (arch == ARCH_X86_64) {
        Emitter e = {.code = image, .values = values, .data = data};
        if (!x86_code(&e, checked, reachable)) {
            return false;
        }
        elf.entries = e.entries;
        elf.state = e.state;
    } else {
        Arm a = {.code = image, .values = values, .data = data, .os = OS_LINUX};
        if (!arm_code(&a, checked, reachable) || !arm_finish(&a)) {
            return false;
        }
        elf.entries = a.entries;
        elf.state = a.state;
    }
    elf.end = image->length;
    header(image, &elf, arch);
    write_sections(image, &elf, checked, reachable);
    return image->length <= INT32_MAX;
}
