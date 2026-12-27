#include "format_run.h"
#include "driver/calls/runtime.h"
#include "fmt/format.h"
#include "host.h"
#include "input.h"
#include <stdlib.h>
#include <string.h>

static bool formatted(Program *program, const Syntax *s, const Node *root, Buffer *out) {
    const FormatResult result = format_source(s, root, out);
    if (result.kind == FORMATTED) {
        return true;
    }
    const Source *file = &s->file;
    size_t line = 1;
    while (line < file->count && file->lines[line] <= result.at) {
        line++;
    }
    Buffer *message = &program->diagnostics;
    write_path(message, file->path);
    write_string(message, ":");
    decimal(message, line);
    write_string(message, ": the formatted text has ");
    write_string(message, result.kind == FORMAT_TREE       ? "another tree"
                          : result.kind == FORMAT_COMMENTS ? "other comments"
                                                           : "errors");
    write_string(message, "\n");
    return false;
}
static size_t first_error(const Syntax *s) {
    size_t at = s->file.text.length + 1;
    for (size_t i = 0; i < s->problem_count; ++i) {
        if (!s->problems[i].warning && s->problems[i].span.start < at) {
            at = s->problems[i].span.start;
        }
    }
    return at;
}
int format_input(Program *program) {
    const char *path = "<stdin>";
    Arena *arena = program->arena;
    Buffer input = {.arena = arena};
    const InputError error = read_standard_input(&input);
    if (error != INPUT_OK) {
        (void)file_problem(program, path, input_reason(error));
        return EXIT_FAILURE;
    }
    const Text text = {input.data ? input.data : "", input.length};
    const Source file = source_make(arena, path, text);
    Syntax module = {.arena = arena, .file = unmarked(arena, file)};
    Syntax manifest = module;
    const Node *root = parse(&module, MODULE);
    const Node *entries = parse(&manifest, MANIFEST);
    Syntax *s = &module;
    if (first_error(&manifest) > first_error(&module)) {
        s = &manifest;
        root = entries;
    }
    if (s->error_count) {
        report(s, &program->diagnostics);
        return EXIT_FAILURE;
    }
    Buffer out = {.arena = arena};
    if (!formatted(program, s, root, &out)) {
        return EXIT_FAILURE;
    }
    return host_write(host_stream(1), (Text){out.data, out.length}) ? EXIT_SUCCESS : EXIT_FAILURE;
}

typedef struct Change Change;
struct Change {
    const char *path;
    Text before, after;
    Change *next;
};
typedef struct {
    Change *first, *last;
    size_t count;
} Changes;
static bool same(Text a, Text b) {
    return a.length == b.length && (!a.length || !memcmp(a.data, b.data, a.length));
}
static bool changed(Program *program, Changes *changes, Source file, Grammar grammar) {
    Arena scratch = {.exhausted = program->arena->exhausted};
    Syntax s = {.arena = &scratch, .file = unmarked(&scratch, file)};
    const Node *root = parse(&s, grammar);
    bool ok = true;
    if (s.error_count) {
        report(&s, &program->diagnostics);
    } else {
        Buffer out = {.arena = &scratch};
        ok = formatted(program, &s, root, &out);
        const Text text = {out.data, out.length};
        if (ok && !same(file.text, text)) {
            Change *change = NEW(program->arena, Change, 1);
            *change = (Change){.path = file.path,
                               .before = file.text,
                               .after = {copy_text(program->arena, text), text.length}};
            if (changes->last) {
                changes->last->next = change;
            } else {
                changes->first = change;
            }
            changes->last = change;
            changes->count++;
        }
    }
    arena_clear(&scratch);
    return ok;
}
static bool load_files(Program *program, Request *requests) {
    Arena *arena = program->arena;
    for (Request *r = requests; r; r = r->next) {
        const char *real = canonical(arena, r->folder);
        if (!real) {
            return file_problem(program, r->folder, NULL);
        }
        const char *shown = shown_folder(r->folder);
        Package *package = NEW(arena, Package, 1);
        *package = (Package){.real = real, .folder = shown};
        const char *manifest = join(arena, shown, "package.hype");
        if (!read_source(program, manifest, &package->manifest.syntax) ||
            !read_modules(program, package)) {
            return false;
        }
        r->package = package;
    }
    return true;
}
// A link may already name a file we wrote. Leave a concurrent edit in place.
static bool replace(Program *program, const Change *change) {
    Arena *arena = program->arena;
    const ArenaMark mark = arena_mark(arena);
    Buffer now = {.arena = arena};
    const char *target = canonical(arena, change->path);
    if (!target) {
        return file_problem(program, change->path, NULL);
    }
    const InputError error = read_text(target, &now);
    if (error != INPUT_OK) {
        return file_problem(program, change->path, input_reason(error));
    }
    const Text text = {now.data, now.length};
    if (!same(text, change->after)) {
        if (!same(text, change->before)) {
            return file_problem(program, change->path,
                                "another program wrote the file, which is left as it is");
        }
        if (!host_replace(arena, target, change->after, EDITED_FILE)) {
            return file_problem(program, change->path, NULL);
        }
    }
    arena_rewind(arena, mark);
    return true;
}

int format_packages(Program *program, const Selection *selection, FormatMode mode) {
    Changes changes = {0};
    if (!load_files(program, selection->requests)) {
        return EXIT_FAILURE;
    }
    if (selection->workspace.path && !changed(program, &changes, selection->workspace, MANIFEST)) {
        return EXIT_FAILURE;
    }
    for (const Request *r = selection->requests; r; r = r->next) {
        const Package *p = r->package;
        if (!changed(program, &changes, p->manifest.syntax.file, MANIFEST)) {
            return EXIT_FAILURE;
        }
        for (const Module *m = p->modules; m; m = m->next) {
            if (!changed(program, &changes, m->syntax->file, MODULE)) {
                return EXIT_FAILURE;
            }
        }
    }
    Buffer names = {.arena = program->arena};
    for (const Change *c = changes.first; c; c = c->next) {
        if (mode == FORMAT_WRITE && !replace(program, c)) {
            break;
        }
        write_path(&names, c->path);
        write_string(&names, "\n");
    }
    if (!host_write(host_stream(1), (Text){names.data, names.length})) {
        return EXIT_FAILURE;
    }
    Buffer *told = &program->diagnostics;
    if (mode == FORMAT_CHECK && changes.count) {
        decimal(told, changes.count);
        write_string(told, changes.count == 1 ? " file is" : " files are");
        write_string(told, " not formatted\n");
    }
    return told->length ? EXIT_FAILURE : EXIT_SUCCESS;
}
