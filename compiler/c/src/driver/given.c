#include "given.h"
#include "files.h"
#include <errno.h>
#include <string.h>

struct Given {
    // The current folder, by its one path from the root, and by the names in that alone.
    const char *real, *folder;
    GivenFile *files;
};

bool take_given(Program *program) {
    Arena *arena = program->arena;
    Buffer input = {.arena = arena};
    struct Given *given = NEW(arena, struct Given, 1);
    *given = (struct Given){.real = canonical(arena, ".")};
    if (!given->real || read_stream(stdin, &input) != INPUT_OK ||
        !split_files(arena, (Text){input.data, input.length}, &given->files)) {
        return false;
    }
    given->folder = plain_path(arena, given->real);
    program->given = given;
    return true;
}

// Where `path` lies in the current folder, which is "" itself. Null where nothing is given, or
// where it is outside. A `..` undoes the name before it by the names alone, on every system.
static const char *inside(const Program *program, const char *path) {
    const struct Given *given = program->given;
    if (!given) {
        return NULL;
    }
    const char *whole = plain_path(program->arena, join(program->arena, given->real, path));
    const size_t length = strlen(given->folder);
    if (strncmp(whole, given->folder, length) != 0) {
        return NULL;
    }
    const char *rest = whole + length;
    if (*rest == '/') {
        return rest + 1;
    }
    return !*rest || given->folder[length - 1] == '/' ? rest : NULL;
}

// What `file` is named below `folder`, or null where it is not there.
static const char *below(const char *file, const char *folder) {
    const size_t length = strlen(folder);
    if (!length) {
        return file;
    }
    return !strncmp(file, folder, length) && file[length] == '/' ? file + length + 1 : NULL;
}

static PathKind given_kind(const struct Given *given, const char *path, Text *text) {
    if (!*path) {
        return PATH_DIRECTORY;
    }
    for (const GivenFile *file = given->files; file; file = file->next) {
        if (!strcmp(file->path, path)) {
            *text = file->text;
            return PATH_FILE;
        }
        if (below(file->path, path)) {
            return PATH_DIRECTORY;
        }
    }
    errno = ENOENT;
    return PATH_MISSING;
}

InputError source_text(const Program *program, const char *path, Buffer *out) {
    const char *in = inside(program, path);
    if (!in) {
        return read_text(path, out);
    }
    Text text = {0};
    const PathKind kind = given_kind(program->given, in, &text);
    if (kind != PATH_FILE) {
        errno = kind == PATH_DIRECTORY ? EISDIR : ENOENT;
        return INPUT_IO;
    }
    append(out, text);
    return utf8_valid(text) ? INPUT_OK : INPUT_UTF8;
}

PathKind source_kind(const Program *program, const char *path) {
    const char *in = inside(program, path);
    Text text = {0};
    return in ? given_kind(program->given, in, &text) : path_kind(program->arena, path);
}

const char *source_real(const Program *program, const char *path) {
    const char *in = inside(program, path);
    if (!in) {
        return canonical(program->arena, path);
    }
    Text text = {0};
    return given_kind(program->given, in, &text) == PATH_MISSING
               ? NULL
               : join(program->arena, program->given->real, in);
}

bool source_folder(const Program *program, const char *path, Directory *dir) {
    const char *in = inside(program, path);
    if (!in) {
        return directory_read(program->arena, path, dir);
    }
    Text text = {0};
    const PathKind kind = given_kind(program->given, in, &text);
    if (kind != PATH_DIRECTORY) {
        errno = kind == PATH_FILE ? ENOTDIR : ENOENT;
        return false;
    }
    for (const GivenFile *file = program->given->files; file; file = file->next) {
        const char *name = below(file->path, in);
        if (name) {
            const size_t length = strcspn(name, "/");
            directory_add(program->arena, dir, copy_text(program->arena, (Text){name, length}));
        }
    }
    directory_sort(dir);
    // A folder is named by each file below it.
    size_t count = 0;
    for (size_t i = 0; i < dir->count; ++i) {
        if (!count || strcmp(dir->names[count - 1].text, dir->names[i].text) != 0) {
            dir->names[count++] = dir->names[i];
        }
    }
    dir->count = count;
    return true;
}
