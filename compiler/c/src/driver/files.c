#include "files.h"
#include "base/arena.h"
#include "given.h"
#include "host.h"
#include "input.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/token.h"
#include <errno.h>
#include <string.h>

struct Given {
    // The current folder, by its one path from the root, and by the names in that alone.
    const char *real, *folder;
    GivenFile *files;
};

bool path_error(Buffer *told, const char *path, const char *reason) {
    const int saved = errno;
    write_path(told, path);
    write_string(told, ": error: ");
    if (reason) {
        write_path(told, reason);
    } else {
        io_reason(told, saved);
    }
    write_string(told, "\n");
    errno = saved;
    return false;
}

bool take_given(Files *files, Buffer *told) {
    static const char input[] = "<stdin>";
    Arena *arena = files->arena;
    Buffer read = {.arena = arena};
    struct Given *given = NEW(arena, struct Given, 1);
    *given = (struct Given){.real = canonical(arena, ".")};
    ++files->counts->looked_up;
    if (!given->real) {
        return path_error(told, input, NULL);
    }
    const InputError error = read_stream(stdin, &read);
    if (error != INPUT_OK) {
        return path_error(told, input, input_reason(error));
    }
    const Text text = {.data = read.data ? read.data : "", .length = read.length};
    if (!utf8_valid(text)) {
        return path_error(told, input, input_reason(INPUT_UTF8));
    }
    if (!split_files(arena, text, &given->files)) {
        return path_error(told, input,
                          "a line `//- ` with a path in the current folder is to start each file");
    }
    given->folder = plain_path(arena, given->real);
    files->given = given;
    return true;
}

// Where `path` lies in the current folder, which is "" itself. Null where nothing is given, or
// where it is outside. A `..` undoes the name before it by the names alone, on every system.
static const char *inside(const Files *files, const char *path) {
    const struct Given *given = files->given;
    if (!given) {
        return NULL;
    }
    const char *whole = plain_path(files->arena, join(files->arena, given->real, path));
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

static InputError read_source(const Files *files, const char *path, Buffer *out) {
    const char *in = inside(files, path);
    if (!in) {
        ++files->counts->opened;
        const InputError result = read_bytes(path, out);
        files->counts->read_bytes += out->length;
        return result;
    }
    Text text = {0};
    const PathKind kind = given_kind(files->given, in, &text);
    if (kind != PATH_FILE) {
        errno = kind == PATH_DIRECTORY ? EISDIR : ENOENT;
        return INPUT_IO;
    }
    append(out, text);
    return INPUT_OK;
}

PathKind source_kind(const Files *files, const char *path) {
    const char *in = inside(files, path);
    Text text = {0};
    if (in) {
        return given_kind(files->given, in, &text);
    }
    ++files->counts->looked_up;
    return path_kind(files->arena, path);
}

const char *source_real(const Files *files, const char *path) {
    const char *in = inside(files, path);
    if (!in) {
        ++files->counts->looked_up;
        return canonical(files->arena, path);
    }
    Text text = {0};
    return given_kind(files->given, in, &text) == PATH_MISSING
               ? NULL
               : join(files->arena, files->given->real, in);
}

bool source_folder(const Files *files, const char *path, Directory *dir) {
    const char *in = inside(files, path);
    if (!in) {
        ++files->counts->looked_up;
        return directory_read(files->arena, path, dir);
    }
    Text text = {0};
    const PathKind kind = given_kind(files->given, in, &text);
    if (kind != PATH_DIRECTORY) {
        errno = kind == PATH_FILE ? ENOTDIR : ENOENT;
        return false;
    }
    for (const GivenFile *file = files->given->files; file; file = file->next) {
        const char *name = below(file->path, in);
        if (name) {
            const size_t length = strcspn(name, "/");
            directory_add(files->arena, dir,
                          copy_text(files->arena, (Text){.data = name, .length = length}));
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

SourceRead source_read(const Files *files, const char *path, Syntax *syntax, Buffer *told) {
    Arena *arena = files->arena;
    Buffer input = {.arena = arena};
    InputError error = read_source(files, path, &input);
    if (error == INPUT_OK && !utf8_valid((Text){.data = input.data, .length = input.length})) {
        error = INPUT_UTF8;
    }
    if (error != INPUT_OK) {
        const bool is_missing = error == INPUT_IO && (errno == ENOENT || errno == ENOTDIR);
        path_error(told, path, input_reason(error));
        return is_missing ? SOURCE_MISSING : SOURCE_UNREADABLE;
    }
    if (!utf8_valid((Text){.data = path, .length = strlen(path)})) {
        path_error(told, path, "the name is not UTF-8");
        return SOURCE_UNREADABLE;
    }
    const Text text = {.data = input.data ? input.data : "", .length = input.length};
    *syntax = (Syntax){.arena = arena, .file = source_make(arena, path, text)};
    return SOURCE_READ;
}

static bool is_longer(const Files *files, const char *path, long size) {
    if (inside(files, path)) {
        return false;
    }
    ++files->counts->opened;
    return input_is_longer(files->arena, path, size);
}

bool source_bytes(const Files *files, const char *path, Text *bytes, Buffer *told) {
    enum { SIZE_LIMIT = 256U << 20U };
    Buffer input = {.arena = files->arena};
    InputError error = INPUT_SIZE;
    // Before it is read, as there may be no memory for it.
    if (!is_longer(files, path, SIZE_LIMIT)) {
        error = read_source(files, path, &input);
    }
    if (error == INPUT_SIZE || (error == INPUT_OK && input.length > SIZE_LIMIT)) {
        return path_error(told, path, "a file in `assets/` has 256 MiB at most");
    }
    if (error != INPUT_OK) {
        return path_error(told, path, input_reason(error));
    }
    *bytes = (Text){.data = input.data ? input.data : "", .length = input.length};
    return true;
}
