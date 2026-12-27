#include "driver/host.h"
#include "driver/known.h"
#include "told.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Writes a case as the packages that `tests/AGENTS.md` says it is.
typedef struct Part Part;
struct Part {
    Package package;
    // Its `workspace.hype`, where it has one.
    Source workspace;
    Module **tail;
    Part *next;
};
typedef struct {
    Arena *arena;
    Part *root;
    const char *name;
} Fixture;
enum { BROKEN = 2, HYPE_ONLY = 77 };

static Part *part_for(Fixture *fixture, const char *folder) {
    Part **tail = &fixture->root;
    while (*tail) {
        if (!strcmp((*tail)->package.folder, folder)) {
            return *tail;
        }
        tail = &(*tail)->next;
    }
    Part *part = NEW(fixture->arena, Part, 1);
    *part =
        (Part){.package = {.folder = folder, .built = !*folder}, .tail = &part->package.modules};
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
    if (!strcmp(path, "workspace")) {
        part->workspace = source_make(arena, join(arena, folder, "workspace.hype"), text);
        return 0;
    }
    const bool manifest = !strcmp(path, "package");
    for (char *s = path; *s; ++s) {
        if (*s == '.') {
            *s = '/';
        }
    }
    const char *file = manifest ? "package.hype" : combine(arena, "src/", path, ".hype");
    Syntax syntax = {.arena = arena, .file = source_make(arena, join(arena, folder, file), text)};
    lex(&syntax);
    if (omitted(&syntax)) {
        return HYPE_ONLY;
    }
    if (manifest) {
        part->package.manifest.syntax = syntax;
    } else {
        part->tail = module_add(part->tail, syntax, path, text);
    }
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
        static const char effects[] = "allow_effects =";
        if (end - line >= sizeof effects - 1 &&
            !memcmp(input.data + line, effects, sizeof effects - 1)) {
            return HYPE_ONLY;
        }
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

static void manifests(Fixture *fixture) {
    Arena *arena = fixture->arena;
    for (Part *part = fixture->root; part; part = part->next) {
        Package *p = &part->package;
        if (!p->manifest.syntax.file.path) {
            const char *text =
                combine(arena, "name = \"corpus.", p->built ? fixture->name : p->folder, "\"\n");
            const char *file = join(arena, p->folder, "package.hype");
            p->manifest.syntax = (Syntax){
                .arena = arena, .file = source_make(arena, file, (Text){text, strlen(text)})};
        }
        read_manifest(&p->manifest, PACKAGE, NULL);
    }
}

static bool materialized(Arena *arena, const char *path, Text text) {
    if (write_file(arena, path, text, SOURCE_FILE)) {
        return true;
    }
    tell(path, INPUT_IO);
    return false;
}
static bool materialize(const Fixture *fixture, const char *folder) {
    Arena *arena = fixture->arena;
    for (const Part *part = fixture->root; part; part = part->next) {
        const Package *p = &part->package;
        const Source *manifest = &p->manifest.syntax.file;
        if (!materialized(arena, join(arena, folder, manifest->path), manifest->text)) {
            return false;
        }
        const Source *workspace = &part->workspace;
        if (workspace->path &&
            !materialized(arena, join(arena, folder, workspace->path), workspace->text)) {
            return false;
        }
        for (const Module *m = p->modules; m; m = m->next) {
            const Source *file = &m->syntax->file;
            if (!materialized(arena, join(arena, folder, file->path), file->text)) {
                return false;
            }
        }
    }
    return true;
}

// Whether a suite has as many cases that are Hype's alone as `expected` says. A case is told by its
// file, so what tells too many leaves out the tests that would show it.
static int count_skipped(Arena *arena, const char *expected, const char *folder) {
    Directory cases = {0};
    if (!directory_read(arena, folder, &cases)) {
        tell(folder, INPUT_IO);
        return BROKEN;
    }
    size_t skipped = 0;
    for (size_t i = 0; i < cases.count; i++) {
        const char *name = cases.names[i].text;
        const size_t length = strlen(name);
        if (length < 5 || strcmp(name + length - 5, ".hype") != 0) {
            continue;
        }
        const ArenaMark mark = arena_mark(arena);
        Fixture fixture = {.arena = arena};
        const int status = split(&fixture, join(arena, folder, name));
        arena_rewind(arena, mark);
        if (status == BROKEN) {
            return BROKEN;
        }
        skipped += status == HYPE_ONLY;
    }
    Buffer found = {.arena = arena};
    decimal(&found, skipped);
    if (equals((Text){found.data, found.length}, expected)) {
        return 0;
    }
    printf("%s has %zu cases that the bootstrap leaves out, and CMakeLists.txt says %s\n", folder,
           skipped, expected);
    return 1;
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

// Writes `LL:COL` for each place in the library in what a compiler or a program said, as
// `without_library_lines` in tests/harness/tests/hype/run.rs does.
static int leave_out_places(Arena *arena, const char *path) {
    Buffer said = {.arena = arena};
    const InputError error = read_text(path, &said);
    if (error != INPUT_OK) {
        tell(path, error);
        return BROKEN;
    }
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
    if (argc < 2 || argc > 4) {
        return BROKEN;
    }
    jmp_buf exhausted;
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        return BROKEN;
    }
    if (argc == 2) {
        const int left = leave_out_places(&arena, argv[1]);
        arena_clear(&arena);
        return left;
    }
    if (argc == 3) {
        const int counted = count_skipped(&arena, argv[1], argv[2]);
        arena_clear(&arena);
        return counted;
    }
    Fixture fixture = {.arena = &arena, .name = argv[1]};
    int status = split(&fixture, argv[2]);
    if (!status) {
        manifests(&fixture);
        if (!materialize(&fixture, argv[3])) {
            status = BROKEN;
        }
    }
    arena_clear(&arena);
    return status;
}
