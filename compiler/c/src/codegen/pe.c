#include "image.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

// PE32+ uses RVAs for every table except the relocated pointers in the data.
// Equal file and section alignment let a byte keep its offset after loading.
enum {
    PAGE = 4096,
    DOS = 64,
    OPTIONAL = DOS + 24,
    DIRECTORY = OPTIONAL + 112,
    SECTIONS = DIRECTORY + 16 * 8
};
static const uint64_t base = UINT64_C(0x140000000);

static void align_page(Buffer *image) {
    repeat(image, 0, align_up(image->length, PAGE) - image->length);
}
static void directory(Buffer *image, size_t index, size_t start, size_t size) {
    patch(image, DIRECTORY + index * 8, start, 4);
    patch(image, DIRECTORY + index * 8 + 4, size, 4);
}
static void section(Buffer *image, size_t index, const char *name, size_t begin, size_t end,
                    uint32_t flags) {
    const size_t at = SECTIONS + index * 40;
    assert(strlen(name) <= 8);
    assert(begin % PAGE == 0);
    memcpy(image->data + at, name, strlen(name));
    patch(image, at + 8, end - begin, 4);
    patch(image, at + 12, begin, 4);
    patch(image, at + 16, align_up(end - begin, PAGE), 4);
    patch(image, at + 20, begin, 4);
    patch(image, at + 36, flags, 4);
}
static void headers(Buffer *image, size_t sections, size_t code, size_t code_size) {
    memcpy(image->data, "MZ", 2);
    patch(image, 60, DOS, 4);
    memcpy(image->data + DOS, "PE", 2);
    patch(image, DOS + 4, 0x8664, 2);
    patch(image, DOS + 6, sections, 2);
    patch(image, DOS + 20, SECTIONS - OPTIONAL, 2);
    patch(image, DOS + 22, 0x22, 2);
    patch(image, OPTIONAL, 0x20b, 2);
    patch(image, OPTIONAL + 4, code_size, 4);
    patch(image, OPTIONAL + 8, image->length - PAGE - code_size, 4);
    patch(image, OPTIONAL + 16, code, 4);
    patch(image, OPTIONAL + 20, code, 4);
    patch(image, OPTIONAL + 24, base, 8);
    patch(image, OPTIONAL + 32, PAGE, 4);
    patch(image, OPTIONAL + 36, PAGE, 4);
    patch(image, OPTIONAL + 40, 6, 2);
    patch(image, OPTIONAL + 48, 6, 2);
    patch(image, OPTIONAL + 56, image->length, 4);
    patch(image, OPTIONAL + 60, PAGE, 4);
    patch(image, OPTIONAL + 68, 3, 2);
    patch(image, OPTIONAL + 70, 0x8160, 2);
    patch(image, OPTIONAL + 72, 8U << 20U, 8);
    patch(image, OPTIONAL + 80, PAGE, 8);
    patch(image, OPTIONAL + 88, 1U << 20U, 8);
    patch(image, OPTIONAL + 96, PAGE, 8);
    patch(image, OPTIONAL + 108, 16, 4);
}

static WindowsImage imports(Buffer *image, const Checked *checked, const bool *reachable) {
    static const char *const names[] = {"ExitProcess", "GetStdHandle", "WriteFile"};
    const Imports api = system_imports(checked, reachable, names, sizeof(names) / sizeof(*names));
    const size_t table = image->length;
    repeat(image, 0, 40);
    const size_t lookup = image->length;
    const size_t width = (api.count + 1) * 8;
    repeat(image, 0, width * 2);
    const size_t slots = lookup + width;
    patch(image, table, lookup, 4);
    patch(image, table + 12, image->length, 4);
    patch(image, table + 16, slots, 4);
    append(image, (Text){"kernel32.dll", sizeof "kernel32.dll"});
    for (size_t i = 0; i < api.count; ++i) {
        repeat(image, 0, image->length % 2);
        patch(image, lookup + i * 8, image->length, 8);
        patch(image, slots + i * 8, image->length, 8);
        little(image, 0, 2);
        append(image, (Text){api.names[i], strlen(api.names[i]) + 1});
    }
    directory(image, 1, table, 40);
    directory(image, 12, slots, width);
    for (const Function *f = checked->functions; f; f = f->next) {
        if (reachable[f->index] && external_function(f)) {
            api.by_index[f->index] = slots + api.by_index[f->index] * 8;
        }
    }
    return (WindowsImage){.exit_process = slots,
                          .std_handle = slots + 8,
                          .write_file = slots + 16,
                          .external = api.by_index};
}

static void relocations(Buffer *image, const Relocation *first, size_t data) {
    const Offsets sorted = relocation_offsets(image, first, data);
    const size_t *offsets = sorted.items;
    const size_t count = sorted.count;
    const size_t table = image->length;
    for (size_t i = 0; i < count;) {
        const size_t page = offsets[i] - offsets[i] % PAGE;
        const size_t start = image->length;
        little(image, page, 4);
        little(image, 0, 4);
        do {
            little(image, 0xa000 + offsets[i++] - page, 2);
        } while (i < count && offsets[i] - page < PAGE);
        if (image->length % 4) {
            little(image, 0, 2);
        }
        patch(image, start + 4, image->length - start, 4);
    }
    directory(image, 5, table, image->length - table);
}

static void unwind_info(Buffer *image, const WindowsImage *api) {
    const size_t table = image->length;
    for (size_t i = 0; i < api->frame_count; ++i) {
        const WindowsFrame *f = &api->frames[i];
        little(image, f->start, 4);
        little(image, f->end, 4);
        little(image, f->info, 4);
    }
    directory(image, 3, table, image->length - table);
}

static void coff_symbols(Buffer *image, const Checked *checked, const bool *reachable,
                         const Emitter *e, size_t code) {
    Buffer names = {.arena = image->arena};
    repeat(&names, 0, 4);
    const size_t start = image->length;
    size_t count = 0;
    for (const Function *f = checked->functions; f; f = f->next) {
        if (!reachable[f->index]) {
            continue;
        }
        little(image, 0, 4);
        little(image, names.length, 4);
        append(&names, (Text){f->qualified, strlen(f->qualified) + 1});
        little(image, e->entries[f->index] - code, 4);
        little(image, 3, 2);
        little(image, 0x20, 2);
        little(image, 2, 1);
        little(image, 0, 1);
        count++;
    }
    patch(&names, 0, names.length, 4);
    append(image, (Text){names.data, names.length});
    patch(image, DOS + 12, start, 4);
    patch(image, DOS + 16, count, 4);
}
bool pe_executable(const Checked *checked, const bool *reachable, const ImageData *values,
                   Buffer *image) {
    repeat(image, 0, PAGE);
    const size_t state = image->length;
    repeat(image, 0, STATE_SIZE);
    section(image, 0, ".data", state, image->length, 0xc0000040U);
    align_page(image);
    const size_t read_only = image->length;
    WindowsImage api = imports(image, checked, reachable);
    repeat(image, 0, align_up(image->length, 4) - image->length);
    // x64 UNWIND_INFO lists prologue operations in reverse order. The entry reserves
    // 40 bytes, normal calls establish RBP, and the thread callback saves RSI and RDI.
    api.entry_info = image->length;
    append(image, (Text){"\1\4\1\0\4\102\0\0", 8});
    api.frame_info = image->length;
    append(image, (Text){"\1\4\2\5\4\3\1\120", 8});
    api.thread_info = image->length;
    append(image, (Text){"\1\3\3\0\3\2\2\160\1\140\0\0", 12});
    api.frames = NEW(image->arena, WindowsFrame, checked->count + 1);
    const size_t data = emit_data(values, image, base);
    section(image, 1, ".rdata", read_only, image->length, 0x40000040);
    align_page(image);
    const size_t code = image->length;
    Emitter e = {.code = image, .values = values, .data = data, .state = state, .windows = &api};
    if (!x86_code(&e, checked, reachable)) {
        return false;
    }
    const size_t end = image->length;
    section(image, 2, ".text", code, end, 0x60000020);
    align_page(image);
    const size_t pdata = image->length;
    unwind_info(image, &api);
    section(image, 3, ".pdata", pdata, image->length, 0x40000040);
    align_page(image);
    size_t count = 4;
    if (data_relocations(values)) {
        const size_t start = image->length;
        relocations(image, data_relocations(values), data);
        section(image, count++, ".reloc", start, image->length, 0x42000040);
        align_page(image);
    }
    if (image->length > INT32_MAX) {
        return false;
    }
    headers(image, count, code, pdata - code);
    coff_symbols(image, checked, reachable, &e, code);
    return image->length <= INT32_MAX;
}
