#include "given.h"
#include "files.h"
#include <errno.h>
#include <string.h>

struct Given {
    // The current folder, by its one path from the root, and by the names in that alone.
    const char *real, *folder;
    GivenFile *files;
};

// Tells what is wrong with the standard input, or by null what `errno` says.
static bool refused(Program *program, const char *reason) {
    Buffer *out = &program->diagnostics;
    const int saved = errno;
    write_string(out, "<stdin>: error: ");
    if (reason) {
        write_string(out, reason);
    } else {
        io_reason(out, saved);
    }
    write_string(out, "\n");
    return false;
}

bool take_given(Program *program) {
    Arena *arena = program->arena;
    Buffer input = {.arena = arena};
    struct Given *given = NEW(arena, struct Given, 1);
    *given = (struct Given){.real = canonical(arena, ".")};
    ++program->files->looked_up;
    if (!given->real) {
        return refused(program, NULL);
    }
    const InputError error = read_stream(stdin, &input);
    if (error != INPUT_OK) {
        return refused(program, input_reason(error));
    }
    const Text text = {.data = input.data ? input.data : "", .length = input.length};
    if (!utf8_valid(text)) {
        return refused(program, input_reason(INPUT_UTF8));
    }
    if (!split_files(arena, text, &given->files)) {
        return refused(program,
                       "a line `//- ` with a path in the current folder is to start each file");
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
        ++program->files->opened;
        const InputError result = read_text(path, out);
        program->files->read_bytes += out->length;
        return result;
    }
    Text text = {0};
    const PathKind kind = given_kind(program->given, in, &text);
    if (kind != PATH_FILE) {
        errno = kind == PATH_DIRECTORY ? EISDIR : ENOENT;
        return INPUT_IO;
    }
    append(out, text);
    return INPUT_OK;
}

PathKind source_kind(const Program *program, const char *path) {
    const char *in = inside(program, path);
    Text text = {0};
    if (in) {
        return given_kind(program->given, in, &text);
    }
    ++program->files->looked_up;
    return path_kind(program->arena, path);
}

const char *source_real(const Program *program, const char *path) {
    const char *in = inside(program, path);
    if (!in) {
        ++program->files->looked_up;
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
        ++program->files->looked_up;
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
            directory_add(program->arena, dir,
                          copy_text(program->arena, (Text){.data = name, .length = length}));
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
