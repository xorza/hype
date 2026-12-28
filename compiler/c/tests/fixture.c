#include "driver/host.h"
#include "told.h"
#include <errno.h>
#include <string.h>

enum { BROKEN = 2 };

// What a manifest of a case has for the repository's folder, as tests/harness/src/repository.rs.
static const char MARK[] = "{repo}";

static Text replaced(Arena *arena, Text text, const char *from, const char *to) {
    const size_t length = strlen(from);
    Buffer out = {.arena = arena};
    size_t start = 0;
    for (size_t at = 0; at + length <= text.length;) {
        if (memcmp(text.data + at, from, length) != 0) {
            at++;
            continue;
        }
        append(&out, (Text){text.data + start, at - start});
        write_string(&out, to);
        at += length;
        start = at;
    }
    append(&out, (Text){text.data + start, text.length - start});
    return (Text){out.data, out.length};
}

static bool materialized(Arena *arena, const char *path, Text text) {
    const WriteError error = write_file(arena, path, text, GENERATED_FILE);
    if (!error.path) {
        return true;
    }
    errno = error.number;
    tell(error.path, INPUT_IO);
    return false;
}

// Whether a path lies in the folder of the case on every system.
static bool is_within(const char *path) {
    return *path && *path != '/' && !strstr(path, "..") && !strpbrk(path, "\\:");
}

static bool is_manifest(const char *path) {
    const char *slash = strrchr(path, '/');
    const char *name = slash ? slash + 1 : path;
    return !strcmp(name, "package.hype") || !strcmp(name, "workspace.hype");
}

// Writes the files of a case into a folder, as `tests/AGENTS.md` has them: a line `//- path` starts
// the one at that path, which runs to the next such line.
static int split(Arena *arena, const char *source, const char *folder, const char *repository) {
    static const char mark[] = "//- ";
    const size_t length = sizeof mark - 1;
    Buffer input = {.arena = arena};
    const InputError error = read_text(source, &input);
    if (error != INPUT_OK) {
        tell(source, error);
        return BROKEN;
    }
    const char *path = NULL;
    size_t start = 0;
    for (size_t line = 0; line <= input.length;) {
        size_t end = line;
        while (end < input.length && input.data[end] != '\n') {
            end++;
        }
        const bool marked = end - line >= length && !memcmp(input.data + line, mark, length);
        if (!line && !marked) {
            return BROKEN;
        }
        if (path && (marked || line == input.length)) {
            Text text = {input.data + start, line - start};
            if (is_manifest(path)) {
                text = replaced(arena, text, MARK, repository);
            }
            if (!materialized(arena, join(arena, folder, path), text)) {
                return BROKEN;
            }
        }
        const size_t next = end + (end < input.length ? 1U : 0U);
        if (marked) {
            while (end > line + length && strchr(" \r\t", input.data[end - 1])) {
                end--;
            }
            path = copy_text(arena, (Text){input.data + line + length, end - line - length});
            if (!is_within(path)) {
                return BROKEN;
            }
            start = next;
        }
        if (line == input.length) {
            break;
        }
        line = next;
    }
    return 0;
}

static size_t digits(Text text, size_t at) {
    const size_t start = at;
    while (at < text.length && text.data[at] >= '0' && text.data[at] <= '9') {
        at++;
    }
    return at - start;
}

// Where the line and the column of a place in the library start, or the line's length where it
// names none.
static size_t place(Text line) {
    static const char extension[] = ".hype:";
    const size_t length = sizeof extension - 1;
    bool library = line.length > 5 && !memcmp(line.data, "hype.", 5);
    size_t folder = 0;
    for (size_t at = 0; at + length <= line.length; at++) {
        if (!memcmp(line.data + at, extension, length)) {
            return library ? at + length : line.length;
        }
        if (line.data[at] == '/') {
            library = library || (at - folder == 7 && !memcmp(line.data + folder, "library", 7));
            folder = at + 1;
        }
    }
    return line.length;
}

// Writes `{repo}` for the repository's folder and `LL:COL` for each place in the library in what a
// compiler or a program said, as `without_library_lines` in tests/harness/tests/hype/run.rs does.
static int leave_out_places(Arena *arena, const char *path, const char *repository) {
    Buffer given = {.arena = arena};
    const InputError error = read_text(path, &given);
    if (error != INPUT_OK) {
        tell(path, error);
        return BROKEN;
    }
    const Text said = replaced(arena, (Text){given.data, given.length}, repository, MARK);
    Buffer kept = {.arena = arena};
    for (size_t start = 0; start < said.length;) {
        size_t end = start;
        while (end < said.length && said.data[end] != '\n') {
            end++;
        }
        end += end < said.length ? 1U : 0U;
        const Text line = {said.data + start, end - start};
        size_t at = place(line);
        const size_t row = digits(line, at);
        const size_t colon = at + row;
        if (row && colon < line.length && line.data[colon] == ':') {
            const size_t column = digits(line, colon + 1);
            const size_t rest = colon + 1 + column;
            if (column && rest < line.length && line.data[rest] == ':') {
                append(&kept, (Text){line.data, at});
                write_string(&kept, "LL:COL");
                at = rest;
            } else {
                at = 0;
            }
        } else {
            at = 0;
        }
        append(&kept, (Text){line.data + at, line.length - at});
        start = end;
    }
    return materialized(arena, path, (Text){kept.data, kept.length}) ? 0 : BROKEN;
}

int main(int argc, char **argv) {
    if (argc != 3 && argc != 4) {
        return BROKEN;
    }
    jmp_buf exhausted;
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        return BROKEN;
    }
    const int status = argc == 3 ? leave_out_places(&arena, argv[1], argv[2])
                                 : split(&arena, argv[1], argv[2], argv[3]);
    arena_clear(&arena);
    return status;
}
