#include "program.h"
#include "host.h"
#include "input.h"
#include "known.h"
#include <errno.h>
#include <string.h>

typedef struct {
    const char *path;
    Text text;
} CoreFile;
#include "core.inc"

const char *join(Arena *arena, const char *base, const char *part) {
    if (*part == '/' || !*base || !strcmp(base, ".")) {
        return part;
    }
    if (!*part || !strcmp(part, ".")) {
        return base;
    }
    const size_t n = strlen(base), m = strlen(part);
    const size_t split = n + (base[n - 1] != '/' ? 1U : 0U);
    char *path = NEW(arena, char, split + m + 1);
    memcpy(path, base, n + 1);
    path[n] = '/';
    memcpy(path + split, part, m + 1);
    return path;
}

static const char *shown(const char *path) {
    while (path[0] == '.' && path[1] == '/') {
        for (path += 2; *path == '/'; ++path) {
        }
    }
    return strcmp(path, ".") ? path : "";
}

static const char *shorten(Arena *arena, const char *path, const char *real) {
    char *shorter = NEW(arena, char, strlen(path) + 2);
    size_t used = 0;
    if (*path == '/') {
        shorter[used++] = '/';
    }
    const char *limit = path + strlen(path);
    for (const char *part = path; part < limit;) {
        size_t n = 0;
        while (n < (size_t)(limit - part) && part[n] != '/') {
            n++;
        }
        const char *next = part + n + (part + n < limit ? 1U : 0U);
        if (n && !(n == 1 && *part == '.')) {
            if (n == 2 && !memcmp(part, "..", 2) && used && shorter[used - 1] != '/') {
                size_t prev = used;
                while (prev && shorter[prev - 1] != '/') {
                    --prev;
                }
                if (used - prev != 2 || memcmp(shorter + prev, "..", 2) != 0) {
                    used = prev > 1 ? prev - 1 : prev;
                    part = next;
                    continue;
                }
            }
            if (used && shorter[used - 1] != '/') {
                shorter[used++] = '/';
            }
            memcpy(shorter + used, part, n);
            used += n;
        }
        part = next;
    }
    shorter[used] = 0;
    const char *resolved = canonical(arena, shorter);
    return resolved && !strcmp(resolved, real) ? shorter : path;
}

static void prefix(Buffer *out, const char *path) {
    write_path(out, path);
    write_string(out, ": error: ");
}
static bool fail(Program *program, const char *path, const char *reason) {
    Buffer *out = &program->diagnostics;
    const int saved = errno;
    prefix(out, path);
    if (reason) {
        write_string(out, reason);
    } else if (saved == ENOENT) {
        write_string(out, "no such file or folder");
    } else if (saved == ENOTDIR) {
        write_string(out, "not a folder");
    } else {
        system_error(out, saved);
    }
    write_string(out, "\n");
    return false;
}

static bool read_file(Program *program, const char *path, Syntax *s) {
    Buffer input = {.arena = program->arena};
    switch (read_text(path, &input)) {
    case INPUT_IO:
        return fail(program, path, NULL);
    case INPUT_UTF8:
        return fail(program, path, "the text is not UTF-8");
    case INPUT_SIZE:
        return fail(program, path, "the file is 4 GiB or larger");
    case INPUT_OK:
        break;
    }
    if (!utf8_valid((Text){path, strlen(path)})) {
        return fail(program, path, "the name is not UTF-8");
    }
    *s = (Syntax){.arena = program->arena,
                  .file = source_make(program->arena, path,
                                      (Text){input.data ? input.data : "", input.length})};
    return true;
}
static void manifest_errors(Manifest *m, Buffer *out) {
    if (m->missing) {
        prefix(out, m->syntax.file.path);
        write_string(out, m->missing);
        write_string(out, "\n");
    }
    report(&m->syntax, out);
}

static bool workspace_at(Program *program, const char *folder, const char *real,
                         Workspace **workspace) {
    for (Workspace *w = program->workspaces; w; w = w->next) {
        if (!strcmp(w->real, real)) {
            *workspace = w;
            return true;
        }
    }
    Workspace *w = NEW(program->arena, Workspace, 1);
    *w = (Workspace){.folder = folder, .real = real, .next = program->workspaces};
    const char *path = join(program->arena, folder, "workspace.hype");
    if (!read_file(program, path, &w->manifest.syntax)) {
        return false;
    }
    read_manifest(&w->manifest, WORKSPACE, NULL);
    program->workspaces = w;
    *workspace = w;
    return true;
}

static bool workspace_of(Program *program, const char *folder, const char *real,
                         Workspace **workspace) {
    Arena *arena = program->arena;
    char *above = copy_text(arena, (Text){real, strlen(real)});
    const char *base = folder;
    for (;;) {
        const char *path = join(arena, above, "workspace.hype");
        const PathKind kind = path_kind(program->arena, path);
        if (kind == PATH_ERROR) {
            return fail(program, path, NULL);
        }
        if (kind != PATH_MISSING) {
            Workspace *found = NULL;
            if (!workspace_at(program, shorten(arena, base, above), above, &found)) {
                return false;
            }
            const char *inner = real + strlen(above);
            if (*inner == '/') {
                inner++;
            }
            if (!manifest_valid(&found->manifest) ||
                entry_find(found->manifest.members, *inner ? inner : ".")) {
                *workspace = found;
            }
            return true;
        }
        char *slash = strrchr(above, '/');
        if (!slash || !strcmp(above, "/")) {
            return true;
        }
        if (slash == above) {
            slash++;
        }
        *slash = 0;
        base = join(arena, base, "..");
    }
}
static bool member_at(Program *program, const Workspace *ws, const char *member, const char **out) {
    if (!strcmp(member, ".")) {
        *out = ws->folder;
        return true;
    }
    const char *path = join(program->arena, ws->folder, member);
    const char *real = canonical(program->arena, path);
    if (!real) {
        return fail(program, path, NULL);
    }
    const char *want = join(program->arena, ws->real, member);
    Workspace *owner = NULL;
    if (!workspace_of(program, path, real, &owner)) {
        return false;
    }
    if (strcmp(real, want) != 0 || owner != ws) {
        Buffer *msg = &program->diagnostics;
        prefix(msg, ws->manifest.syntax.file.path);
        write_string(msg, "the member `");
        write_path(msg, member);
        write_string(msg, "` is behind a link, or in a workspace of its own\n");
        return false;
    }
    *out = path;
    return true;
}

bool packages_for(Program *program, const Command *command, Request **out) {
    Arena *arena = program->arena;
    const char *folder = shown(command->package);
    const char *path = join(arena, folder, "workspace.hype");
    const PathKind kind = path_kind(program->arena, path);
    if (kind == PATH_ERROR) {
        return fail(program, path, NULL);
    }
    if (kind == PATH_MISSING) {
        *out = NEW(arena, Request, 1);
        **out = (Request){.folder = command->package};
        return true;
    }
    const char *real = canonical(arena, folder);
    if (!real) {
        return fail(program, folder, NULL);
    }
    Workspace *ws = NULL;
    if (!workspace_at(program, folder, real, &ws)) {
        return false;
    }
    if (!manifest_valid(&ws->manifest)) {
        manifest_errors(&ws->manifest, &program->diagnostics);
        return false;
    }
    const bool single = command->kind == COMMAND_INTERPRET ||
                        (command->kind == COMMAND_BUILD && command->options.output);
    Request **tail = out;
    Request *root = NULL;
    for (const Entry *e = ws->manifest.members; e; e = e->next) {
        const char *member = NULL;
        if (!member_at(program, ws, e->name, &member)) {
            return false;
        }
        if (command->kind != COMMAND_CHECK &&
            (e->next || e != ws->manifest.members || strcmp(member, folder) != 0)) {
            const char *main_path = join(arena, member, "src/main.hype");
            const PathKind main_kind = path_kind(arena, main_path);
            if (main_kind == PATH_ERROR) {
                return fail(program, main_path, NULL);
            }
            if (main_kind == PATH_MISSING) {
                continue;
            }
        }
        Request *req = NEW(arena, Request, 1);
        *req = (Request){.folder = member};
        if (!strcmp(member, folder)) {
            root = req;
        }
        *tail = req;
        tail = &req->next;
    }
    if (command->kind != COMMAND_CHECK && !*out) {
        return fail(program, path, "no member has a `src/main.hype`");
    }
    if (single && root) {
        *out = root;
        root->next = NULL;
    }
    if (single && *out && (*out)->next) {
        Buffer *msg = &program->diagnostics;
        prefix(msg, path);
        write_string(msg, "several members have a program:");
        for (const Request *r = *out; r; r = r->next) {
            write_string(msg, r == *out ? " `" : ", `");
            write_path(msg, r->folder);
            write_string(msg, "`");
        }
        write_string(msg, ": the command takes the folder of one\n");
        return false;
    }
    return true;
}

bool module_omitted(const Package *package, const char *name) {
    for (const Omitted *file = package->omitted; file; file = file->next) {
        if (!strcmp(file->name, name)) {
            return true;
        }
    }
    return false;
}

Module **module_add(Module **tail, Syntax syntax, const char *name, Text source) {
    Module *module = NEW(syntax.arena, Module, 1);
    *module = (Module){.syntax = NEW(syntax.arena, Syntax, 1), .name = name, .source = source};
    *module->syntax = syntax;
    module->root = parse(module->syntax, MODULE);
    *tail = module;
    return &module->next;
}

typedef struct Folder Folder;
struct Folder {
    const char *path, *real, *name;
    size_t depth;
    Folder *next;
};
// The one path from the root of `name` in a folder, at `path`. What a link leads to has another, by
// which an editor and a link beside it know it.
static const char *real_path_in(Program *program, const Folder *folder, const char *name,
                                const char *path) {
    const char *real = canonical(program->arena, path);
    if (!real) {
        (void)fail(program, path, NULL);
        return NULL;
    }
    // Some systems find `src` by a name in letters of another size.
    const char *want = join(program->arena, folder->real, name);
    size_t i = 0;
    const size_t exact = folder->name ? strlen(want) : strlen(want) - strlen(name);
    while (want[i] && (real[i] == want[i] ||
                       (i >= exact && ((unsigned char)real[i] | 32U) == (unsigned char)want[i]))) {
        i++;
    }
    if (want[i] || real[i]) {
        (void)fail(
            program, path,
            "this is a link, and a module has one path: what two packages share is a package of "
            "its own");
        return NULL;
    }
    return real;
}
static bool modules(Program *program, Package *package) {
    Arena *arena = program->arena;
    const Folder above = {.real = package->real};
    Folder root = {.path = join(arena, package->folder, "src"), .name = ""};
    root.real = real_path_in(program, &above, "src", root.path);
    if (!root.real) {
        return false;
    }
    ModuleList list = module_list(package);
    for (const Folder *folder = &root; folder;) {
        Directory dir = {0};
        if (!directory_read(arena, folder->path, &dir)) {
            return fail(program, folder->path, NULL);
        }
        Folder *children = NULL;
        Folder **end = &children;
        for (size_t i = 0; i < dir.count; i++) {
            const char *name = dir.names[i].text;
            const char *path = join(arena, folder->path, name);
            const PathKind kind = path_kind(program->arena, path);
            if (kind == PATH_ERROR || kind == PATH_MISSING) {
                return fail(program, path, NULL);
            }
            const size_t length = strlen(name);
            if (kind != PATH_DIRECTORY &&
                (length <= 5 || strcmp(name + length - 5, ".hype") != 0)) {
                continue;
            }
            if (!utf8_valid((Text){name, length})) {
                return fail(program, path, "the name is not UTF-8");
            }
            if (kind == PATH_DIRECTORY) {
                if (folder->depth == 32) {
                    return fail(program, path, "folders are nested too deep");
                }
                const char *real = real_path_in(program, folder, name, path);
                if (!real) {
                    return false;
                }
                *end = NEW(arena, Folder, 1);
                **end = (Folder){.path = path,
                                 .real = real,
                                 .name = join(arena, folder->name, name),
                                 .depth = folder->depth + 1};
                end = &(*end)->next;
                continue;
            }
            if (!real_path_in(program, folder, name, path)) {
                return false;
            }
            const char *stem = copy_text(arena, (Text){name, length - 5});
            Syntax syntax = {0};
            if (!read_file(program, path, &syntax)) {
                return false;
            }
            known_module(&list, syntax, join(arena, folder->name, stem));
        }
        *end = folder->next;
        folder = children;
    }
    return true;
}

typedef struct OpenPackage OpenPackage;
struct OpenPackage {
    Package *package;
    const Dependency *dependency;
    Import **tail;
    OpenPackage *parent;
};
static bool cycle(Program *program, const OpenPackage *top, const Package *to) {
    Buffer *msg = &program->diagnostics;
    prefix(msg, to->manifest.syntax.file.path);
    write_string(msg, "the package depends on itself: ");
    Request *chain = NULL;
    for (const OpenPackage *o = top; o->package != to; o = o->parent) {
        Request *e = NEW(program->arena, Request, 1);
        *e = (Request){.folder = o->package->folder, .next = chain};
        chain = e;
    }
    const char *folder = *to->folder ? to->folder : ".";
    write_path(msg, folder);
    for (const Request *r = chain; r; r = r->next) {
        write_string(msg, " -> ");
        write_path(msg, *r->folder ? r->folder : ".");
    }
    write_string(msg, " -> ");
    write_path(msg, folder);
    write_string(msg, "\n");
    return false;
}

static Package *loaded(const Program *program, const char *real) {
    for (Package *p = program->packages; p; p = p->next) {
        if (!strcmp(real, p->real)) {
            return p;
        }
    }
    return NULL;
}
static const char *executable_name(const Manifest *manifest) {
    return manifest->executable ? manifest->executable : strchr(manifest->name, '.') + 1;
}
static bool unique_executable(Program *program, const Package *package, const char *name) {
    const Workspace *ws = package->workspace;
    Arena *arena = program->arena;
    for (const Entry *member = ws->manifest.members; member; member = member->next) {
        const char *real = join(arena, ws->real, member->name);
        if (!strcmp(real, package->real)) {
            continue;
        }
        const char *folder = join(arena, ws->folder, member->name);
        const char *main_path = join(arena, folder, "src/main.hype");
        const PathKind kind = path_kind(arena, main_path);
        if (kind == PATH_ERROR) {
            return fail(program, main_path, NULL);
        }
        if (kind == PATH_MISSING) {
            continue;
        }
        const Package *found = loaded(program, real);
        Manifest other = {0};
        if (!found) {
            const char *path = join(arena, folder, "package.hype");
            if (path_kind(arena, path) == PATH_MISSING) {
                continue;
            }
            if (!read_file(program, path, &other.syntax)) {
                return false;
            }
            if (!read_manifest(&other, MEMBER, &ws->manifest)) {
                continue;
            }
        }
        const Manifest *peer = found ? &found->manifest : &other;
        if (strcmp(package->manifest.name, peer->name) != 0 &&
            !strcmp(name, executable_name(peer))) {
            Buffer *out = &program->diagnostics;
            prefix(out, ws->manifest.syntax.file.path);
            write_string(out, "the executables of `");
            write_string(out, package->manifest.name);
            write_string(out, "` and `");
            write_string(out, peer->name);
            write_string(out, "` are both `");
            write_string(out, name);
            write_string(out, "`: an `executable` in the manifest of one names it another way\n");
            return false;
        }
    }
    return true;
}
const char *destination(Program *program, const Package *package) {
    Arena *arena = program->arena;
    const char *folder = package->workspace ? package->workspace->folder : package->folder;
    const char *name = executable_name(&package->manifest);
    if (package->workspace && !unique_executable(program, package, name)) {
        return NULL;
    }
    if (program->target.os == OS_WINDOWS) {
        name = combine(arena, name, ".exe", "");
    }
    const char *target = combine(arena, target_arch_name(program->target.arch), "-",
                                 target_os_name(program->target.os));
    return join(arena, join(arena, join(arena, folder, "build"), target), name);
}
void append_package(Program *program, Package *p) {
    p->index = program->package_count++;
    if (program->last) {
        program->last->next = p;
    } else {
        program->packages = p;
    }
    program->last = p;
    if (manifest_valid(&p->manifest) && p->manifest.name &&
        !strcmp(p->manifest.name, "hype.core")) {
        program->core = p;
    }
}
static OpenPackage *open_package(Program *program, const char *folder, const char *real,
                                 OpenPackage *parent) {
    Arena *arena = program->arena;
    Package *p = NEW(arena, Package, 1);
    *p = (Package){.folder = folder, .real = real, .built = parent == NULL};
    const char *path = join(arena, folder, "package.hype");
    if (!read_file(program, path, &p->manifest.syntax) ||
        !workspace_of(program, folder, real, &p->workspace)) {
        return NULL;
    }
    const Manifest *ws = p->workspace ? &p->workspace->manifest : NULL;
    read_manifest(&p->manifest, ws ? MEMBER : PACKAGE, ws && manifest_valid(ws) ? ws : NULL);
    if (!modules(program, p)) {
        return NULL;
    }
    append_package(program, p);
    OpenPackage *open = NEW(arena, OpenPackage, 1);
    *open = (OpenPackage){p, p->manifest.dependencies, &p->imports, parent};
    return open;
}

// The checker visits dependencies in stack order. Reading their manifests still
// follows declaration order, including which path reports a failure first.
bool order_packages(Program *program) {
    typedef struct {
        Package *package;
        bool ready;
    } Visit;
    typedef enum { NEW_PACKAGE, OPEN, DONE } State;
    const ArenaMark mark = arena_mark(program->arena);
    size_t capacity = program->package_count + 1;
    for (const Package *p = program->packages; p; p = p->next) {
        for (const Import *edge = p->imports; edge; edge = edge->next) {
            ++capacity;
        }
    }
    State *states = NEW(program->arena, State, program->package_count);
    Visit *stack = NEW(program->arena, Visit, capacity);
    size_t count = program->package_count;
    for (Package *p = program->packages; p; p = p->next) {
        states[p->index] = NEW_PACKAGE;
        stack[count - p->index - 1] = (Visit){.package = p};
    }
    if (program->core) {
        stack[count++] = (Visit){.package = program->core};
    }
    Package **tail = &program->first;
    while (count) {
        Visit visit = stack[--count];
        Package *p = visit.package;
        State *state = &states[p->index];
        if (visit.ready) {
            *state = DONE;
            *tail = p;
            tail = &p->following;
        } else if (*state == OPEN) {
            arena_rewind(program->arena, mark);
            return false;
        } else if (*state == NEW_PACKAGE) {
            *state = OPEN;
            stack[count++] = (Visit){.package = p, .ready = true};
            for (const Import *edge = p->imports; edge; edge = edge->next) {
                stack[count++] = (Visit){.package = edge->package};
            }
        }
    }
    *tail = NULL;
    arena_rewind(program->arena, mark);
    return true;
}

static bool load(Program *program, const char *folder) {
    Arena *arena = program->arena;
    const char *real = canonical(arena, folder);
    if (!real) {
        return fail(program, folder, NULL);
    }
    Package *known = loaded(program, real);
    if (known) {
        known->built = true;
        return true;
    }
    OpenPackage *open = open_package(program, shown(folder), real, NULL);
    if (!open) {
        return false;
    }
    while (open) {
        const Dependency *d = open->dependency;
        if (!d) {
            open = open->parent;
            continue;
        }
        open->dependency = d->next;
        const char *base = d->shared ? open->package->workspace->folder : open->package->folder;
        const char *path = join(arena, base, d->path);
        const char *resolved = canonical(arena, path);
        if (!resolved) {
            return fail(program, path, NULL);
        }
        Package *to = loaded(program, resolved);
        OpenPackage *next = open;
        if (to) {
            for (const OpenPackage *ancestor = open; ancestor; ancestor = ancestor->parent) {
                if (ancestor->package == to) {
                    return cycle(program, open, to);
                }
            }
        } else {
            next = open_package(program, shorten(arena, path, resolved), resolved, open);
            if (!next) {
                return false;
            }
            to = next->package;
        }
        Import *import = NEW(arena, Import, 1);
        *import = (Import){d, to, NULL};
        *open->tail = import;
        open->tail = &import->next;
        open = next;
    }
    return true;
}

void embed_core(Program *program) {
    Arena *arena = program->arena;
    Package *p = NEW(arena, Package, 1);
    *p = (Package){.folder = "hype.core", .real = "hype.core", .embedded = true};
    ModuleList list = module_list(p);
    for (size_t i = 0; i < sizeof files / sizeof *files; i++) {
        const char *path = files[i].path;
        Syntax syntax = {.arena = arena,
                         .file = source_make(arena, join(arena, p->folder, path), files[i].text)};
        if (!i) {
            p->manifest.syntax = syntax;
            read_manifest(&p->manifest, PACKAGE, NULL);
        } else {
            const char *name = copy_text(arena, (Text){path + 4, strlen(path) - 9});
            known_module(&list, syntax, name);
        }
    }
    append_package(program, p);
}

static bool load_workspace(Program *program, const Request *requests) {
    for (const Request *r = requests; r; r = r->next) {
        if (!load(program, r->folder)) {
            return false;
        }
    }
    if (program->core) {
        return true;
    }
    for (Workspace *ws = program->workspaces; ws; ws = ws->next) {
        if (!manifest_valid(&ws->manifest)) {
            continue;
        }
        bool active = false;
        for (const Package *p = program->packages; p; p = p->next) {
            if (p->built && p->workspace == ws) {
                active = true;
            }
        }
        if (!active) {
            continue;
        }
        for (const Entry *m = ws->manifest.members; m; m = m->next) {
            const char *folder = join(program->arena, ws->folder, m->name);
            const char *path = join(program->arena, folder, "package.hype");
            if (path_kind(program->arena, path) == PATH_MISSING) {
                continue;
            }
            Manifest candidate = {0};
            if (!read_file(program, path, &candidate.syntax)) {
                return false;
            }
            if (read_manifest(&candidate, MEMBER, NULL) && candidate.name &&
                !strcmp(candidate.name, "hype.core")) {
                if (!load(program, folder)) {
                    return false;
                }
                if (program->core) {
                    program->core->built = false;
                }
                return true;
            }
        }
    }
    embed_core(program);
    return true;
}

bool load_packages(Program *program, const Request *requests) {
    if (!load_workspace(program, requests)) {
        return false;
    }
    for (Workspace *w = program->workspaces; w; w = w->next) {
        Import **tail = &w->shared;
        for (const Dependency *d = w->manifest.dependencies; d; d = d->next) {
            if (!d->options) {
                continue;
            }
            // A workspace may configure a package built on its own. An unused
            // dependency need not exist on disk.
            const char *path = join(program->arena, w->folder, d->path);
            const char *real = canonical(program->arena, path);
            Package *to = real ? loaded(program, real) : NULL;
            if (to) {
                *tail = NEW(program->arena, Import, 1);
                **tail = (Import){.package = to, .dependency = d};
                tail = &(*tail)->next;
            }
        }
    }
    return order_packages(program);
}

static void module_name(const Module *m, Buffer *out) {
    if (!strcmp(m->name, "core") || !strncmp(m->name, "core/", 5)) {
        prefix(out, m->syntax->file.path);
        write_string(out, "`core` starts a path in the package that every other one sees, so no "
                          "module of a package's own is named so\n");
        return;
    }
    for (const char *name = m->name; *name;) {
        const size_t n = strcspn(name, "/");
        const Text part = {name, n};
        bool valid = n > 0 && keyword(part) == T_IDENT;
        for (size_t i = 0; i < n; i++) {
            const char c = name[i];
            if (c != '_' && !(c >= 'a' && c <= 'z') && !(c >= 'A' && c <= 'Z') &&
                !(i && c >= '0' && c <= '9')) {
                valid = false;
            }
        }
        if (!valid) {
            prefix(out, m->syntax->file.path);
            write_string(out, "`");
            append(out, part);
            write_string(out, "` names no module: a file or a folder under `src` is named as a "
                              "name is written, and no keyword\n");
        }
        name += n;
        if (*name) {
            name++;
        }
    }
}
bool report_errors(Program *program) {
    Buffer *out = &program->diagnostics;
    for (Workspace *ws = program->workspaces; ws; ws = ws->next) {
        manifest_errors(&ws->manifest, out);
    }
    bool wrong = out->length != 0;
    for (Package *p = program->packages; p; p = p->next) {
        size_t before = out->length;
        manifest_errors(&p->manifest, out);
        wrong = wrong || out->length != before;
        for (Module *m = p->modules; m; m = m->next) {
            before = out->length;
            module_name(m, out);
            wrong = wrong || out->length != before || m->syntax->error_count != 0;
            if (m->syntax != &p->manifest.syntax) {
                report(m->syntax, out);
            }
        }
    }
    return wrong;
}
