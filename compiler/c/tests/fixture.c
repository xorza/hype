#include "driver/host.h"
#include "driver/input.h"
#include "driver/prepare.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// tests/AGENTS.md. Keep the source order of the fixture for checker diagnostics.
typedef struct Part Part;
struct Part {
    Package package;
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
        part->tail = module_add(part->tail, syntax, path);
    }
    return 0;
}

static int split(Fixture *fixture, const char *source) {
    Buffer input = {.arena = fixture->arena};
    if (read_text(source, &input) != INPUT_OK) {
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

static bool materialize(const Fixture *fixture, const char *folder) {
    Arena *arena = fixture->arena;
    for (const Part *part = fixture->root; part; part = part->next) {
        const Package *p = &part->package;
        const Source *manifest = &p->manifest.syntax.file;
        if (!write_file(arena, join(arena, folder, manifest->path), manifest->text, SOURCE_FILE)) {
            return false;
        }
        for (const Module *m = p->modules; m; m = m->next) {
            const Source *file = &m->syntax.file;
            if (!write_file(arena, join(arena, folder, file->path), file->text, SOURCE_FILE)) {
                return false;
            }
        }
    }
    return true;
}

static bool connect_packages(Program *program) {
    Arena *arena = program->arena;
    for (Package *p = program->packages; p; p = p->next) {
        Import **tail = &p->imports;
        for (const Dependency *d = p->manifest.dependencies; d; d = d->next) {
            const char *slash = strrchr(d->path, '/');
            const char *name = slash ? slash + 1 : d->path;
            for (Package *to = program->packages; to; to = to->next) {
                if (to != p && !strcmp(to->folder, name)) {
                    *tail = NEW(arena, Import, 1);
                    **tail = (Import){d, to, NULL};
                    tail = &(*tail)->next;
                    break;
                }
            }
        }
    }
    bool *done = NEW(arena, bool, program->package_count);
    memset(done, 0, program->package_count * sizeof(*done));
    size_t remaining = program->package_count;
    while (remaining) {
        const size_t before = remaining;
        for (Package *p = program->packages; p; p = p->next) {
            if (done[p->index]) {
                continue;
            }
            const Import *edge = p->imports;
            while (edge && done[edge->package->index]) {
                edge = edge->next;
            }
            if (!edge) {
                finish_package(program, p);
                done[p->index] = true;
                remaining--;
            }
        }
        if (remaining == before) {
            return false;
        }
    }
    if (!program->core) {
        embed_core(program);
    }
    return true;
}

static int checked_case(Fixture *fixture, Dump form) {
    Program program = {.arena = fixture->arena,
                       .target = {ARCH_AARCH64, OS_LINUX},
                       .diagnostics = {.arena = fixture->arena}};
    for (Part *part = fixture->root; part; part = part->next) {
        append_package(&program, &part->package);
    }
    if (!connect_packages(&program)) {
        return BROKEN;
    }
    Checked checked = {.program = &program};
    Buffer dump = {.arena = fixture->arena};
    const bool valid = prepare(&checked);
    if (valid) {
        dump_checked(&checked, form, &dump);
    }
    const Buffer *out = &program.diagnostics;
    if ((out->length && fwrite(out->data, 1, out->length, stderr) != out->length) ||
        (dump.length && fwrite(dump.data, 1, dump.length, stdout) != dump.length)) {
        return BROKEN;
    }
    return valid ? EXIT_SUCCESS : EXIT_FAILURE;
}

int main(int argc, char **argv) {
    if (argc != 5) {
        return BROKEN;
    }
    jmp_buf exhausted;
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        return BROKEN;
    }
    Fixture fixture = {.arena = &arena, .name = argv[2]};
    int status = split(&fixture, argv[3]);
    if (!status) {
        manifests(&fixture);
        if (!strcmp(argv[1], "check") || !strcmp(argv[1], "mir")) {
            status = checked_case(&fixture, !strcmp(argv[1], "check") ? DUMP_HIR : DUMP_MIR);
        } else if (strcmp(argv[1], "files") != 0 || !materialize(&fixture, argv[4])) {
            status = BROKEN;
        }
    }
    arena_clear(&arena);
    return status;
}
