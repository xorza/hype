#include "driver/host.h"
#include "told.h"
#include <errno.h>
#include <string.h>

// Writes a case as the packages that `tests/AGENTS.md` says it is.
typedef struct Part Part;
typedef struct File File;
struct File {
    const char *path;
    Text text;
    File *next;
};
struct Part {
    const char *folder;
    bool manifest;
    File *files, **tail;
    Part *next;
};
typedef struct {
    Arena *arena;
    Part *root;
    const char *name;
    const char *repository;
} Fixture;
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

static Part *part_for(Fixture *fixture, const char *folder) {
    Part **tail = &fixture->root;
    while (*tail) {
        if (!strcmp((*tail)->folder, folder)) {
            return *tail;
        }
        tail = &(*tail)->next;
    }
    Part *part = NEW(fixture->arena, Part, 1);
    *part = (Part){.folder = folder, .tail = &part->files};
    *tail = part;
    return part;
}

static int section(Fixture *fixture, char *path, Text text) {
    Arena *arena = fixture->arena;
    const char *folder = "";
    char *slash = strchr(path, '/');
    if (slash) {
        *slash = 0;
        folder = path;
        path = slash + 1;
    }
    if (strchr(folder, '.') || strchr(path, '/') || !*path || *path == '.' || strstr(path, "..") ||
        strchr(folder, '\\') || strchr(path, '\\') || strchr(folder, ':') || strchr(path, ':')) {
        return BROKEN;
    }
    Part *part = part_for(fixture, folder);
    const char *name = NULL;
    if (!strcmp(path, "workspace") || !strcmp(path, "package")) {
        text = replaced(arena, text, MARK, fixture->repository);
    }
    if (!strcmp(path, "workspace")) {
        name = "workspace.hype";
    } else if (!strcmp(path, "package")) {
        part->manifest = true;
        name = "package.hype";
    } else {
        for (char *s = path; *s; ++s) {
            if (*s == '.') {
                *s = '/';
            }
        }
        name = combine(arena, "src/", path, ".hype");
    }
    File *file = NEW(arena, File, 1);
    *file = (File){.path = name, .text = text};
    *part->tail = file;
    part->tail = &file->next;
    return 0;
}

static int split(Fixture *fixture, const char *source) {
    Buffer input = {.arena = fixture->arena};
    const InputError error = read_text(source, &input);
    if (error != INPUT_OK) {
        tell(source, error);
        return BROKEN;
    }
    (void)part_for(fixture, "");
    char *name = copy_text(fixture->arena, (Text){"main", 4});
    size_t start = 0;
    bool blank = true;
    for (size_t line = 0; line < input.length;) {
        size_t end = line;
        while (end < input.length && input.data[end] != '\n') {
            end++;
        }
        const size_t next = end + (end < input.length ? 1U : 0U);
        // Match the split of tests/harness/src/fixture.rs.
        if (end - line >= 4 && !memcmp(input.data + line, "//- ", 4)) {
            if (start || !blank) {
                int result = section(fixture, name, (Text){input.data + start, line - start});
                if (result) {
                    return result;
                }
            }
            while (end > line + 4 && strchr(" \r\t", input.data[end - 1])) {
                end--;
            }
            name = copy_text(fixture->arena, (Text){input.data + line + 4, end - line - 4});
            start = next;
        } else if (blank) {
            for (size_t i = line; i < end; i++) {
                if (!strchr(" \r\t", input.data[i])) {
                    blank = false;
                    break;
                }
            }
        }
        line = next;
    }
    return section(fixture, name,
                   (Text){input.data ? input.data + start : "", input.length - start});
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
static bool materialize(const Fixture *fixture, const char *folder) {
    Arena *arena = fixture->arena;
    for (const Part *part = fixture->root; part; part = part->next) {
        const char *base = join(arena, folder, part->folder);
        if (!part->manifest) {
            const char *name = *part->folder ? part->folder : fixture->name;
            const char *text = combine(arena, "name = \"corpus.", name, "\"\n");
            if (!materialized(arena, join(arena, base, "package.hype"),
                              (Text){text, strlen(text)})) {
                return false;
            }
        }
        for (const File *file = part->files; file; file = file->next) {
            if (!materialized(arena, join(arena, base, file->path), file->text)) {
                return false;
            }
        }
    }
    return true;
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
    if (argc != 3 && argc != 5) {
        return BROKEN;
    }
    jmp_buf exhausted;
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        return BROKEN;
    }
    if (argc == 3) {
        const int left = leave_out_places(&arena, argv[1], argv[2]);
        arena_clear(&arena);
        return left;
    }
    Fixture fixture = {.arena = &arena, .name = argv[1], .repository = argv[4]};
    int status = split(&fixture, argv[2]);
    if (!status && !materialize(&fixture, argv[3])) {
        status = BROKEN;
    }
    arena_clear(&arena);
    return status;
}
