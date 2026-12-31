#include "given.h"
#include "base/arena.h"
#include "source/text.h"
#include <string.h>

static const char mark[] = "//- ";

// Whether a path names a file in the folder of the files on every system.
static bool is_within(const char *path) {
    for (const char *name = path;; ++name) {
        const size_t length = strcspn(name, "/");
        if (!length || (length == 1 && *name == '.')) {
            return false;
        }
        name += length;
        if (!*name) {
            return !strstr(path, "..") && !strpbrk(path, "\\:");
        }
    }
}

bool split_files(Arena *arena, Text input, GivenFile **out) {
    const size_t length = sizeof mark - 1;
    GivenFile *last = NULL;
    size_t start = 0;
    for (size_t line = 0; line < input.length;) {
        const char *newline = memchr(input.data + line, '\n', input.length - line);
        size_t end = newline ? (size_t)(newline - input.data) : input.length;
        const size_t next = end + (newline ? 1U : 0U);
        if (end - line >= length && !memcmp(input.data + line, mark, length)) {
            while (end > line + length && strchr(" \r\t", input.data[end - 1])) {
                --end;
            }
            if (last) {
                last->text = (Text){.data = input.data + start, .length = line - start};
            }
            GivenFile *file = NEW(arena, GivenFile, 1);
            *file = (GivenFile){.path = copy_text(arena, (Text){.data = input.data + line + length,
                                                                .length = end - line - length})};
            if (!is_within(file->path)) {
                return false;
            }
            *(last ? &last->next : out) = file;
            last = file;
            start = next;
        } else if (!last) {
            return false;
        }
        line = next;
    }
    if (last) {
        last->text = (Text){.data = input.data + start, .length = input.length - start};
    }
    return last != NULL;
}
