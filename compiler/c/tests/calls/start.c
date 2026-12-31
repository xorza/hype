#include "base/bytes.h"
#include "calls.h"
#include "sema/machine/storage.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include "target/platform.h"
#include <string.h>

Word give_bytes(Storage *s, Text bytes, size_t alignment) {
    const Layout layout = laid_out(bytes.length, alignment);
    const Word ptr = allocate_heap(s, layout);
    const Cells dest = access_memory(s, ptr, layout, MODIFY);
    if (!s->fault) {
        put_bytes(dest, bytes);
    }
    return ptr;
}
static Word text_list(Storage *s, const char *first, char *const *strings, size_t count) {
    const Layout layout = laid_out((count + (first ? 2U : 1U)) * 8, 8);
    const Word ptr = allocate_heap(s, layout);
    const Cells list = access_memory(s, ptr, layout, MODIFY);
    if (s->fault) {
        return (Word){0};
    }
    size_t index = 0;
    if (first) {
        put_word(list, give_bytes(s, (Text){.data = first, .length = strlen(first) + 1}, 1));
        index++;
    }
    for (size_t i = 0; i < count; i++) {
        const char *str = strings[i];
        put_word(cells_at(list, index++ * 8),
                 give_bytes(s, (Text){.data = str, .length = strlen(str) + 1}, 1));
    }
    put_number(cells_at(list, index * 8), 8, 0);
    return ptr;
}
static void unit(Buffer *out, uint32_t value) {
    unsigned char bytes[2] = {0};
    write_bits(bytes, 2, value);
    append(out, (Text){.data = (const char *)bytes, .length = 2});
}
void append_wide(Buffer *out, const char *str) {
    const size_t length = strlen(str);
    for (size_t i = 0; i < length;) {
        const unsigned char ch = (unsigned char)str[i];
        const size_t size = ch < 128 ? 1U : ch < 224 ? 2U : ch < 240 ? 3U : 4U;
        // Keep a non-UTF-8 byte invalid when the target reads UTF-16.
        if (size > length - i || !utf8_valid((Text){.data = str + i, .length = size})) {
            unit(out, 0xdc00U + ch);
            i++;
            continue;
        }
        const uint32_t cp = scalar(str, &i);
        if (cp <= 0xffff) {
            unit(out, cp);
        } else {
            unit(out, 0xd800U + ((cp - 0x10000U) >> 10U));
            unit(out, 0xdc00U + (cp & 0x3ffU));
        }
    }
}
static void command_arg(Buffer *line, const char *arg) {
    unit(line, ' ');
    unit(line, '"');
    Buffer quoted = {.arena = line->arena};
    size_t slashes = 0;
    for (const char *at = arg; *at; at++) {
        if (*at == '"') {
            repeat(&quoted, '\\', slashes + 1);
        }
        slashes = *at == '\\' ? slashes + 1 : 0;
        append(&quoted, (Text){.data = at, .length = 1});
    }
    repeat(&quoted, '\\', slashes);
    repeat(&quoted, 0, 1);
    append_wide(line, quoted.data);
    unit(line, '"');
}
void start_system(System *io, Cells state) {
    Storage *s = io->storage;
    io->scratch.arena.memory = s->arena->memory;
    const char *name = io->program->packages->folder.shown;
    char *const *env = io->host.environment;
    const size_t count = (size_t)io->arguments.count;
    if (io->program->target.os == OS_WINDOWS) {
        Buffer *line = &io->command_line, *vars = &io->variables;
        line->arena = vars->arena = s->arena;
        unit(line, '"');
        append_wide(line, name);
        unit(line, '"');
        for (size_t i = 0; i < count; i++) {
            command_arg(line, io->arguments.values[i]);
        }
        unit(line, 0);
        for (size_t i = 0; env[i]; i++) {
            append_wide(vars, env[i]);
            unit(vars, 0);
        }
        unit(vars, 0);
        return;
    }
    if (io->program->target.os == OS_MACOS) {
        io->mac_error = give_bytes(s, (Text){.data = "\0\0\0", .length = 4}, 4);
    }
    size_t vars = 0;
    while (env[vars]) {
        vars++;
    }
    put_number(state, 8, count + 1);
    put_word(cells_at(state, 8), text_list(s, name, io->arguments.values, count));
    put_word(cells_at(state, 16), text_list(s, NULL, env, vars));
}
