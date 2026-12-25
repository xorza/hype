#include "arm.h"
#include "base/bytes.h"
#include "base/sha256.h"
#include <assert.h>
#include <string.h>

// mach-o/loader.h and mach-o/fixup-chains.h. File offsets equal image-relative
// addresses. The loader fills the import slots and pointers in __DATA_CONST.
enum {
    PAGE_SIZE = 16384,
    HEADER_SPACE = 4096,
    HASH_PAGE = 4096,
    HASH_SIZE = 32,
    IMPORT_COUNT = 2,
    SEGMENT_COUNT = 4,
    SIGNATURE_HEADER = 20,
    DIRECTORY_SIZE = 88
};
static const uint64_t base = UINT64_C(1) << 32U;
static const char *const imports[IMPORT_COUNT] = {"_exit", "_write"};
static const char identity[] = "a.out";

typedef struct {
    size_t start, end;
} Range;
typedef struct {
    Buffer bytes;
    size_t count;
} Header;
typedef struct {
    size_t text_end, slots, data_end, linkedit, symbols, indirect;
    size_t local_count;
    Range names, signature;
} Mach;

static void pad(Buffer *out, size_t multiple) {
    repeat(out, 0, align_up(out->length, multiple) - out->length);
}
static void named(Buffer *out, const char *name) {
    append(out, (Text){name, strlen(name) + 1});
}
static void command(Header *h, uint32_t kind, size_t size) {
    little(&h->bytes, kind, 4);
    little(&h->bytes, size, 4);
    ++h->count;
}
static void name16(Buffer *out, const char *name) {
    const size_t size = strlen(name);
    assert(size <= 16);
    append(out, (Text){name, size});
    repeat(out, 0, 16 - size);
}
static void segment(Header *header, const char *name, Range file, unsigned permissions,
                    size_t sections, unsigned flags) {
    command(header, 0x19, 72 + 80 * sections);
    Buffer *h = &header->bytes;
    name16(h, name);
    const size_t size = file.end - file.start;
    little(h, permissions ? base + file.start : 0, 8);
    little(h, permissions ? align_up(size, PAGE_SIZE) : base, 8);
    little(h, file.start, 8);
    little(h, size, 8);
    little(h, permissions, 4);
    little(h, permissions, 4);
    little(h, sections, 4);
    little(h, flags, 4);
}
static void section(Buffer *h, const char *segment_name, const char *name, Range file,
                    unsigned alignment, uint32_t flags) {
    name16(h, name);
    name16(h, segment_name);
    little(h, base + file.start, 8);
    little(h, file.end - file.start, 8);
    little(h, file.start, 4);
    little(h, alignment, 4);
    repeat(h, 0, 8);
    little(h, flags, 4);
    repeat(h, 0, 12);
}

static void linkedit(Header *header, uint32_t code, Range file) {
    command(header, code, 16);
    little(&header->bytes, file.start, 4);
    little(&header->bytes, file.end - file.start, 4);
}
static void library(Header *header, const char *path) {
    command(header, 0xc, align_up(24 + strlen(path) + 1, 8));
    little(&header->bytes, 24, 4);
    repeat(&header->bytes, 0, 12);
    named(&header->bytes, path);
    pad(&header->bytes, 8);
}
static void write_header(Buffer *out, Mach m) {
    Header header = {.bytes = {.arena = out->arena}};
    Buffer *h = &header.bytes;
    little(h, 0xfeedfacf, 4);
    little(h, 0x0100000c, 4);
    little(h, 0, 4);
    little(h, 2, 4);
    repeat(h, 0, 8);
    little(h, 0x200085, 4);
    little(h, 0, 4);
    segment(&header, "__PAGEZERO", (Range){0}, 0, 0, 0);
    segment(&header, "__TEXT", (Range){0, m.slots}, 5, 1, 0);
    section(h, "__TEXT", "__text", (Range){HEADER_SPACE, m.text_end}, 2, 0x80000400);
    const size_t data = m.slots + IMPORT_COUNT * sizeof(uint64_t);
    segment(&header, "__DATA_CONST", (Range){m.slots, m.linkedit}, 3, data == m.data_end ? 1 : 2,
            0x10);
    section(h, "__DATA_CONST", "__got", (Range){m.slots, data}, 3, 6);
    if (data < m.data_end) {
        section(h, "__DATA_CONST", "__const", (Range){data, m.data_end}, 3, 0);
    }
    segment(&header, "__LINKEDIT", (Range){m.linkedit, m.signature.end}, 1, 0, 0);
    linkedit(&header, 0x80000034, (Range){m.linkedit, m.symbols});
    command(&header, 2, 24);
    little(h, m.symbols, 4);
    little(h, m.local_count + IMPORT_COUNT, 4);
    little(h, m.names.start, 4);
    little(h, m.names.end - m.names.start, 4);
    command(&header, 0xb, 80);
    little(h, 0, 4);
    little(h, m.local_count, 4);
    little(h, m.local_count, 4);
    little(h, 0, 4);
    little(h, m.local_count, 4);
    little(h, IMPORT_COUNT, 4);
    repeat(h, 0, 24);
    little(h, m.indirect, 4);
    little(h, IMPORT_COUNT, 4);
    repeat(h, 0, 16);
    command(&header, 0xe, align_up(12 + sizeof "/usr/lib/dyld", 8));
    little(h, 12, 4);
    named(h, "/usr/lib/dyld");
    pad(h, 8);
    command(&header, 0x1b, 24);
    const size_t uuid = h->length;
    repeat(h, 0, 16);
    command(&header, 0x32, 24);
    little(h, 1, 4);
    little(h, 12U << 16U, 4);
    little(h, 12U << 16U, 4);
    little(h, 0, 4);
    command(&header, 0x80000028, 24);
    little(h, HEADER_SPACE, 8);
    little(h, 0, 8);
    library(&header, "/usr/lib/libSystem.B.dylib");
    linkedit(&header, 0x1d, m.signature);
    patch(h, 16, header.count, 4);
    patch(h, 20, h->length - 32, 4);
    assert(h->length <= HEADER_SPACE);
    memcpy(out->data, h->data, h->length);
    unsigned char digest[HASH_SIZE];
    sha256((Text){out->data, out->length}, digest);
    digest[6] = (unsigned char)((digest[6] & 15U) | 0x40U);
    digest[8] = (unsigned char)((digest[8] & 63U) | 0x80U);
    memcpy(out->data + uuid, digest, 16);
}

static void chained_fixups(Buffer *out, Mach m, const Checked *checked) {
    const size_t pages = (m.linkedit - m.slots) / PAGE_SIZE;
    const Offsets relocs =
        relocation_offsets(out, checked->relocations, m.slots + IMPORT_COUNT * sizeof(uint64_t));
    const size_t begin = out->length;
    little(out, 0, 4);
    little(out, 32, 4);
    repeat(out, 0, 8);
    little(out, IMPORT_COUNT, 4);
    little(out, 1, 4);
    repeat(out, 0, 8);
    const size_t starts = out->length;
    little(out, SEGMENT_COUNT, 4);
    repeat(out, 0, SEGMENT_COUNT * sizeof(uint32_t));
    pad(out, 8);
    patch(out, starts + 12, out->length - starts, 4);
    little(out, 22 + pages * 2, 4);
    little(out, PAGE_SIZE, 2);
    little(out, 6, 2);
    little(out, m.slots, 8);
    little(out, 0, 4);
    little(out, pages, 2);
    const size_t page_start = out->length;
    repeat(out, 0xff, 2 * pages);
    size_t previous = 0;
    for (size_t i = 0; i < IMPORT_COUNT + relocs.count; i++) {
        const size_t at = i < IMPORT_COUNT ? m.slots + i * 8 : relocs.items[i - IMPORT_COUNT];
        const size_t page = (at - m.slots) / PAGE_SIZE;
        if (!previous || previous / PAGE_SIZE != at / PAGE_SIZE) {
            patch(out, page_start + 2 * page, at % PAGE_SIZE, 2);
        } else {
            const uint64_t old = read_bits((const unsigned char *)out->data + previous, 8);
            const size_t step = (at - previous) / 4;
            patch(out, previous, old | ((uint64_t)step << 51U), 8);
        }
        previous = at;
    }
    pad(out, 4);
    patch(out, begin + 8, out->length - begin, 4);
    size_t offset = 1;
    for (size_t i = 0; i < IMPORT_COUNT; i++) {
        little(out, (offset << 9U) | 1U, 4);
        offset += strlen(imports[i]) + 1;
    }
    patch(out, begin + 12, out->length - begin, 4);
    repeat(out, 0, 1);
    for (size_t i = 0; i < IMPORT_COUNT; ++i) {
        named(out, imports[i]);
    }
    pad(out, 8);
}

static void symbols(Arm *a, Mach *m, const Checked *checked, const bool *reachable) {
    Buffer *out = a->code;
    Buffer names = {.arena = out->arena};
    named(&names, " ");
    m->symbols = out->length;
    for (const Function *f = checked->functions; f; f = f->next) {
        if (reachable[f->index]) {
            little(out, names.length, 4);
            little(out, 0x10e, 4);
            little(out, base + a->entries[f->index], 8);
            named(&names, f->qualified);
            ++m->local_count;
        }
    }
    for (size_t i = 0; i < IMPORT_COUNT; ++i) {
        little(out, names.length, 4);
        little(out, 0x01000001, 4);
        little(out, 0, 8);
        named(&names, imports[i]);
    }
    m->indirect = out->length;
    for (size_t i = 0; i < IMPORT_COUNT; ++i) {
        little(out, m->local_count + i, 4);
    }
    m->names.start = out->length;
    append(out, (Text){names.data, names.length});
    pad(out, 16);
    m->names.end = out->length;
}

// A CodeDirectory's fields are big endian, unlike the rest of the image.
static void big(Buffer *out, uint64_t value, size_t bytes) {
    for (size_t i = bytes; i; i--) {
        repeat(out, (char)(value >> ((i - 1) * 8)), 1);
    }
}
static void sign_image(Buffer *out, Mach m, size_t count) {
    const size_t size = m.signature.end - m.signature.start;
    big(out, 0xfade0cc0, 4);
    big(out, size, 4);
    big(out, 1, 4);
    big(out, 0, 4);
    big(out, SIGNATURE_HEADER, 4);
    big(out, 0xfade0c02, 4);
    big(out, size - SIGNATURE_HEADER, 4);
    big(out, 0x20400, 4);
    big(out, 0x20002, 4);
    big(out, DIRECTORY_SIZE + sizeof identity, 4);
    big(out, DIRECTORY_SIZE, 4);
    big(out, 0, 4);
    big(out, count, 4);
    big(out, m.signature.start, 4);
    append(out, (Text){"\40\2\0\14", 4});
    repeat(out, 0, 32);
    big(out, m.slots, 8);
    big(out, 1, 8);
    append(out, (Text){identity, sizeof identity});
    assert(out->length == m.signature.start + SIGNATURE_HEADER + DIRECTORY_SIZE + sizeof identity);
    for (size_t offset = 0; offset < m.signature.start; offset += HASH_PAGE) {
        const size_t left = m.signature.start - offset;
        unsigned char hash[HASH_SIZE];
        sha256((Text){out->data + offset, left > HASH_PAGE ? HASH_PAGE : left}, hash);
        append(out, (Text){(const char *)hash, sizeof hash});
    }
    assert(out->length == m.signature.end);
}

bool macho_executable(const Checked *checked, const bool *reachable, Buffer *image) {
    Arm arm = {.code = image, .os = OS_MACOS};
    repeat(image, 0, HEADER_SPACE);
    if (!arm_code(&arm, checked, reachable)) {
        return false;
    }
    Mach m = {.text_end = image->length};
    pad(image, PAGE_SIZE);
    m.slots = arm.imports = image->length;
    for (size_t i = 0; i < IMPORT_COUNT; i++) {
        little(image, (UINT64_C(1) << 63U) | i, 8);
    }
    arm.data = emit_data(checked, image, 0);
    m.data_end = image->length;
    pad(image, PAGE_SIZE);
    m.linkedit = image->length;
    if ((m.linkedit - m.slots) / PAGE_SIZE > UINT16_MAX || !arm_finish(&arm, checked, reachable)) {
        return false;
    }
    chained_fixups(image, m, checked);
    symbols(&arm, &m, checked, reachable);
    if (image->length > INT32_MAX) {
        return false;
    }
    const size_t count = align_up(image->length, HASH_PAGE) / HASH_PAGE;
    const size_t size = SIGNATURE_HEADER + DIRECTORY_SIZE + sizeof identity + count * HASH_SIZE;
    m.signature = (Range){image->length, image->length + size};
    write_header(image, m);
    sign_image(image, m, count);
    return true;
}
