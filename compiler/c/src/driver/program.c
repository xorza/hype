#include "program.h"
#include "base/arena.h"
#include "files.h"
#include "folder.h"
#include "graph.h"
#include "host.h"
#include "manifest/manifest.h"
#include "programs.h"
#include "sema/program/program.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/lexer.h"
#include "syntax/node.h"
#include "syntax/parser.h"
#include "syntax/token.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    const char *path;
    Text text;
} LibraryFile;
// The path of each is from the folder of the library, and the manifest of `core` is the first.
#include "library.inc"
#include "source/diagnostic.h"

Text library_version(void) {
    static const char key[] = "\n    version: \"";
    const char *line = strstr(library_files[0].text.data, key);
    assert(line);
    const char *start = line + sizeof key - 1;
    const char *end = strchr(start, '"');
    assert(end);
    return (Text){.data = start, .length = (size_t)(end - start)};
}

static Module **module_add(Module **tail, Syntax syntax, const char *name) {
    Module *module = NEW(syntax.arena, Module, 1);
    *module = (Module){.syntax = NEW(syntax.arena, Syntax, 1), .name = name};
    *module->syntax = syntax;
    lex(module->syntax);
    module->root = parse(module->syntax, MODULE);
    *tail = module;
    return &module->next;
}

// The packages of a program as their files are read.
typedef struct {
    Program *program;
    Graph *graph;
    const Request *requests;
    // The members that are the library's, or null for what this compiler has.
    PackageNode *own[LIBRARY_COUNT];
    Package **tail;
} Loading;

// The one path from the root of `name` in a folder whose own is `folder`, at `path`. Null, which is
// told, for what a link leads to: that has another, by which an editor and a link beside it know
// it. Some systems find `src` by a name in letters of another size.
static const char *real_path_in(const Graph *graph, const char *folder, const char *name,
                                const char *path, bool any_case) {
    const char *real = source_real(graph->files, path);
    if (!real) {
        path_error(graph->told, path, NULL);
        return NULL;
    }
    const char *want = join(graph->files->arena, folder, name);
    const size_t exact = strlen(want) - (any_case ? strlen(name) : 0);
    size_t i = 0;
    while (want[i] && (real[i] == want[i] ||
                       (i >= exact && ((unsigned char)real[i] | 32U) == (unsigned char)want[i]))) {
        i++;
    }
    if (want[i] || real[i]) {
        path_error(graph->told, path,
                   "this is a link, and a file of a package has one path: what two share is a "
                   "package of its own");
        return NULL;
    }
    return real;
}

typedef struct SourceFolder SourceFolder;
struct SourceFolder {
    // `name` is the way to it from `src`.
    const char *path, *real, *name;
    size_t depth;
    SourceFolder *next;
};
typedef struct SourceFile SourceFile;
struct SourceFile {
    const char *path, *name;
    SourceFile *next;
};

// Finds what a folder has: its files whose names end with `ending`, each named without it, and the
// folders in it before those that wait already.
static bool list_folder(const Graph *graph, const SourceFolder *folder, const char *ending,
                        SourceFolder **waiting, SourceFile ***files) {
    enum { FOLDER_DEPTH_MAX = 32 };
    const size_t end = strlen(ending);
    Arena *arena = graph->files->arena;
    Directory dir = {0};
    if (!source_folder(graph->files, folder->path, &dir)) {
        return path_error(graph->told, folder->path, NULL);
    }
    SourceFolder *others = *waiting;
    for (size_t i = 0; i < dir.count; i++) {
        const char *name = dir.names[i].text;
        const char *path = join(arena, folder->path, name);
        const size_t length = strlen(name);
        if (!utf8_valid((Text){.data = name, .length = length})) {
            return path_error(graph->told, path, "the name is not UTF-8");
        }
        const PathKind kind = source_kind(graph->files, path);
        if (kind == PATH_ERROR || kind == PATH_MISSING) {
            return path_error(graph->told, path, NULL);
        }
        const bool is_file = length > end && !strcmp(name + length - end, ending);
        if (kind != PATH_DIRECTORY && !is_file) {
            continue;
        }
        if (kind == PATH_DIRECTORY && folder->depth == FOLDER_DEPTH_MAX) {
            return path_error(graph->told, path, "folders are nested too deep");
        }
        const char *real = real_path_in(graph, folder->real, name, path, false);
        if (!real) {
            return false;
        }
        if (kind == PATH_DIRECTORY) {
            *waiting = NEW(arena, SourceFolder, 1);
            **waiting = (SourceFolder){.path = path,
                                       .real = real,
                                       .name = join(arena, folder->name, name),
                                       .depth = folder->depth + 1,
                                       .next = others};
            waiting = &(*waiting)->next;
        } else {
            const char *stem = copy_text(arena, (Text){.data = name, .length = length - end});
            **files = NEW(arena, SourceFile, 1);
            ***files = (SourceFile){.path = path, .name = join(arena, folder->name, stem)};
            *files = &(**files)->next;
        }
    }
    return true;
}

// Finds the files below the folder `name` of a package whose names end with `ending`.
static bool find_files(const Graph *graph, const Package *package, const char *name,
                       const char *ending, SourceFile **found) {
    const Files *files = graph->files;
    const char *path = file_in(files, &package->folder, name);
    const char *real = real_path_in(graph, package->folder.real, name, path, true);
    if (!real) {
        return false;
    }
    SourceFolder *waiting = NEW(files->arena, SourceFolder, 1);
    *waiting = (SourceFolder){.path = path, .real = real, .name = ""};
    while (waiting) {
        const SourceFolder *folder = waiting;
        waiting = folder->next;
        if (!list_folder(graph, folder, ending, &waiting, &found)) {
            return false;
        }
    }
    return true;
}

// Reads the modules of a package, once all of them are found.
static bool read_modules(const Graph *graph, Package *package) {
    const Files *files = graph->files;
    SourceFile *found = NULL;
    if (!find_files(graph, package, "src", ".hype", &found)) {
        return false;
    }
    Module **tail = &package->modules;
    for (const SourceFile *f = found; f; f = f->next) {
        Syntax syntax = {0};
        if (source_read(files, f->path, &syntax, graph->told) != SOURCE_READ) {
            return false;
        }
        tail = module_add(tail, syntax, f->name);
    }
    return true;
}

// Reads what a package may embed, where it has a folder of that.
static bool read_assets(const Graph *graph, Package *package) {
    static const char folder[] = "assets";
    const Files *files = graph->files;
    if (source_kind(files, file_in(files, &package->folder, folder)) == PATH_MISSING) {
        return true;
    }
    SourceFile *found = NULL;
    if (!find_files(graph, package, folder, "", &found)) {
        return false;
    }
    Asset **tail = &package->assets;
    for (const SourceFile *f = found; f; f = f->next) {
        *tail = NEW(files->arena, Asset, 1);
        **tail = (Asset){.path = f->name, .stored = SIZE_MAX};
        if (!source_bytes(files, f->path, &(*tail)->bytes, graph->told)) {
            return false;
        }
        tail = &(*tail)->next;
    }
    return true;
}

static void append_package(Loading *loading, Package *p) {
    Program *program = loading->program;
    p->index = program->package_count++;
    *loading->tail = p;
    loading->tail = &p->next;
    if (p->library != LIBRARY_NONE) {
        program->library[p->library] = p;
    }
}

static PackageRole role_of(const Loading *loading, const Package *p) {
    for (const Request *r = loading->requests; r; r = r->next) {
        if (same_folder(&r->folder, &p->folder)) {
            return ROLE_BUILT;
        }
    }
    return ROLE_DEPENDENCY;
}

// Which of the library a package is: one of its name that is asked for, or a member of the
// workspace of what is. Any other of such a name is told of as an error.
static Library library_of(const Loading *loading, const PackageNode *node) {
    const Package *p = &node->package;
    if (p->manifest.state != MANIFEST_READ) {
        return LIBRARY_NONE;
    }
    const Library which = library_named(p->manifest.name);
    const bool is_it =
        !loading->program->library[which] && (loading->own[which] == node || p->role == ROLE_BUILT);
    return is_it ? which : LIBRARY_NONE;
}

static bool read_package(Loading *loading, PackageNode *node) {
    const Graph *graph = loading->graph;
    Package *p = &node->package;
    if (node->unread.length) {
        append(graph->told, (Text){.data = node->unread.data, .length = node->unread.length});
        return false;
    }
    if (!read_modules(graph, p) || !read_assets(graph, p)) {
        return false;
    }
    p->role = role_of(loading, p);
    p->library = library_of(loading, node);
    node->loaded = true;
    append_package(loading, p);
    return true;
}

// A package whose dependencies are being read, and the one to read next.
typedef struct OpenPackage OpenPackage;
struct OpenPackage {
    Package *package;
    const Dependency *next;
    Import **tail;
    OpenPackage *outer;
};
static size_t library_depth(Library library) {
    return (size_t)(library == LIBRARY_NONE ? LIBRARY_COUNT : library) - LIBRARY_CORE;
}
static OpenPackage *open_package(const Loading *loading, Package *package, OpenPackage *outer) {
    // How many packages the longest way from it goes through is known once these are read. Each
    // goes through the library.
    package->depth = library_depth(package->library);
    OpenPackage *open = NEW(loading->program->arena, OpenPackage, 1);
    *open = (OpenPackage){.package = package,
                          .next = package->manifest.dependencies,
                          .tail = &package->imports,
                          .outer = outer};
    return open;
}

// Tells of packages that depend on each other: `top`, and each around it as far as `to`.
static bool cycle(const Graph *graph, const OpenPackage *top, const Package *to) {
    typedef struct Step Step;
    struct Step {
        const Package *package;
        const Step *next;
    };
    Arena *arena = graph->files->arena;
    const Step last = {.package = to};
    const Step *steps = &last;
    for (const OpenPackage *o = top; o; o = o->package == to ? NULL : o->outer) {
        Step *step = NEW(arena, Step, 1);
        *step = (Step){.package = o->package, .next = steps};
        steps = step;
    }
    Buffer reason = {.arena = arena};
    write_string(&reason, "the package depends on itself: ");
    for (const Step *s = steps; s; s = s->next) {
        const char *folder = s->package->folder.shown;
        write_string(&reason, *folder ? folder : ".");
        write_string(&reason, s->next ? " -> " : "");
    }
    repeat(&reason, 0, 1);
    return path_error(graph->told, to->manifest.syntax.file.path, reason.data);
}

// Reads a package that is not read, and what it depends on, depth first in the order that the
// manifests have, which is the order in which what cannot be read is told.
static bool load(Loading *loading, PackageNode *node) {
    if (node->loaded) {
        return true;
    }
    Program *program = loading->program;
    if (!read_package(loading, node)) {
        return false;
    }
    OpenPackage *open = open_package(loading, &node->package, NULL);
    while (open) {
        Package *from = open->package;
        const Dependency *d = open->next;
        if (!d) {
            open = open->outer;
            if (open && open->package->depth <= from->depth) {
                open->package->depth = from->depth + 1;
            }
            continue;
        }
        open->next = d->next;
        const Folder *base = d->shared ? &from->workspace->folder : &from->folder;
        PackageNode *needed = graph_reached(loading->graph, base, d->path);
        Package *to = &needed->package;
        const bool was_read = needed->loaded;
        if (was_read) {
            for (const OpenPackage *o = open; o; o = o->outer) {
                if (o->package == to) {
                    return cycle(loading->graph, open, to);
                }
            }
            if (from->depth <= to->depth) {
                from->depth = to->depth + 1;
            }
        } else if (!read_package(loading, needed)) {
            return false;
        }
        Import *import = NEW(program->arena, Import, 1);
        *import = (Import){.dependency = d, .package = to};
        *open->tail = import;
        open->tail = &import->next;
        if (!was_read) {
            open = open_package(loading, to, open);
        }
    }
    return true;
}

static void embed_library(Loading *loading, Library library) {
    static const char manifest[] = "package.hon", folder[] = "src/", ending[] = ".hype";
    Arena *arena = loading->program->arena;
    const char *name = library_name(library);
    Package *p = NEW(arena, Package, 1);
    *p = (Package){.folder.shown = name,
                   .role = ROLE_EMBEDDED,
                   .library = library,
                   .depth = library_depth(library)};
    Module **tail = &p->modules;
    for (size_t i = 0; i < sizeof library_files / sizeof *library_files; i++) {
        const char *path = strchr(library_files[i].path, '/');
        assert(path);
        const Text of = {.data = library_files[i].path,
                         .length = (size_t)(path - library_files[i].path)};
        if (library_labelled(of) != library) {
            continue;
        }
        ++path;
        const Syntax syntax = {
            .arena = arena,
            .file = source_make(arena, join(arena, name, path), library_files[i].text)};
        if (!strcmp(path, manifest)) {
            p->manifest.syntax = syntax;
            read_manifest(&p->manifest, PACKAGE, NULL);
        } else {
            const size_t around = sizeof folder + sizeof ending - 2;
            const Text module = {.data = path + sizeof folder - 1, .length = strlen(path) - around};
            tail = module_add(tail, syntax, copy_text(arena, module));
        }
    }
    append_package(loading, p);
}

// Those asked for by one command are in one workspace.
static const Workspace *asked_workspace(Graph *graph, const Request *requests) {
    for (const Request *r = requests; r; r = r->next) {
        const Workspace *ws = graph_package(graph, r->folder)->package.workspace;
        if (ws) {
            return ws;
        }
    }
    return NULL;
}

// Puts each package after those that it depends on. None depends on itself, as that was told of.
static void order_packages(Program *program) {
    typedef struct {
        Package *package;
        bool ready;
    } Visit;
    typedef enum { NEW_PACKAGE, OPEN, DONE } State;
    Arena scratch = {.memory = program->arena->memory};
    size_t capacity = program->package_count + LIBRARY_COUNT;
    for (const Package *p = program->packages; p; p = p->next) {
        for (const Import *edge = p->imports; edge; edge = edge->next) {
            ++capacity;
        }
    }
    State *states = NEW(&scratch, State, program->package_count);
    Visit *stack = NEW(&scratch, Visit, capacity);
    size_t count = program->package_count;
    for (Package *p = program->packages; p; p = p->next) {
        states[p->index] = NEW_PACKAGE;
        stack[count - p->index - 1] = (Visit){.package = p};
    }
    // Each of the others depends on these, `std` on `core` too, which no manifest says.
    for (Library which = LIBRARY_STD; which != LIBRARY_NONE; --which) {
        if (program->library[which]) {
            stack[count++] = (Visit){.package = program->library[which]};
        }
    }
    Package **tail = &program->first;
    while (count) {
        Visit visit = stack[--count];
        Package *p = visit.package;
        State *state = &states[p->index];
        assert(visit.ready == (*state == OPEN));
        if (visit.ready) {
            *state = DONE;
            *tail = p;
            tail = &p->following;
        } else if (*state == NEW_PACKAGE) {
            *state = OPEN;
            stack[count++] = (Visit){.package = p, .ready = true};
            for (const Import *edge = p->imports; edge; edge = edge->next) {
                stack[count++] = (Visit){.package = edge->package};
            }
        }
    }
    *tail = NULL;
    arena_clear(&scratch);
}

static int by_rank(const void *a, const void *b) {
    const Package *left = *(Package *const *)a;
    const Package *right = *(Package *const *)b;
    if (left->depth != right->depth) {
        return left->depth < right->depth ? 1 : -1;
    }
    const char *left_name = left->manifest.name ? left->manifest.name : "";
    const char *right_name = right->manifest.name ? right->manifest.name : "";
    const int names = strcmp(left_name, right_name);
    if (names) {
        return names;
    }
    return (left->index > right->index) - (left->index < right->index);
}

// The order is `Rank`'s in `driver/src/package_texts.hype`, which says why it is so.
static void rank_packages(Program *program) {
    Arena scratch = {.memory = program->arena->memory};
    Package **ranked = (Package **)NEW(&scratch, Package *, program->package_count);
    size_t count = 0;
    for (Package *p = program->packages; p; p = p->next) {
        ranked[count++] = p;
    }
    qsort((void *)ranked, count, sizeof *ranked, by_rank);
    Package **tail = &program->packages;
    for (size_t i = 0; i < count; i++) {
        ranked[i]->index = i;
        *tail = ranked[i];
        tail = &ranked[i]->next;
    }
    *tail = NULL;
    arena_clear(&scratch);
}

static bool has_workspace(const Program *program, const Workspace *workspace) {
    for (const Workspace *ws = program->workspaces; ws; ws = ws->next) {
        if (ws == workspace) {
            return true;
        }
    }
    return false;
}

// The workspaces of the packages, each with those that its file sets options of. An unused
// dependency need not exist.
static void take_workspaces(Program *program, Graph *graph) {
    Workspace **tail = &program->workspaces;
    for (const Package *p = program->packages; p; p = p->next) {
        Workspace *ws = p->workspace;
        if (!ws || has_workspace(program, ws)) {
            continue;
        }
        *tail = ws;
        tail = &ws->next;
        Import **shared = &ws->shared;
        for (const Dependency *d = ws->manifest.dependencies; d; d = d->next) {
            if (!d->options) {
                continue;
            }
            PackageNode *node = graph_reached(graph, &ws->folder, d->path);
            if (node->loaded) {
                *shared = NEW(program->arena, Import, 1);
                **shared = (Import){.package = &node->package, .dependency = d};
                shared = &(*shared)->next;
            }
        }
    }
}

static bool has_text(Text text, const char *word) {
    const size_t length = strlen(word);
    const char *at = text.data;
    for (size_t left = text.length; left >= length;) {
        const char *next = memchr(at, *word, left - length + 1);
        if (!next) {
            return false;
        }
        if (!memcmp(next, word, length)) {
            return true;
        }
        left -= (size_t)(next - at) + 1;
        at = next + 1;
    }
    return false;
}
// The rule is that of `may_need_std` in `packages/src/package_texts.hype`, which says why it is so.
static bool may_need_std(const Program *program) {
    if (program->reads_std) {
        return true;
    }
    for (const Package *p = program->packages; p; p = p->next) {
        if (p->role == ROLE_EMBEDDED) {
            continue;
        }
        if (p->manifest.uses_std || p->manifest.state != MANIFEST_READ) {
            return true;
        }
        for (const Module *m = p->modules; m; m = m->next) {
            const Text text = m->syntax->file.text;
            if (has_text(text, "std") || has_text(text, "test") || has_text(text, "bench")) {
                return true;
            }
        }
    }
    return false;
}

bool load_packages(Program *program, Graph *graph, const Request *requests) {
    Loading loading = {
        .program = program, .graph = graph, .requests = requests, .tail = &program->packages};
    const Workspace *ws = asked_workspace(graph, requests);
    if (ws && !graph_library(graph, ws, loading.own)) {
        return false;
    }
    for (const Request *r = requests; r; r = r->next) {
        if (!load(&loading, graph_package(graph, r->folder))) {
            return false;
        }
    }
    for (Library which = LIBRARY_CORE; which < LIBRARY_COUNT; ++which) {
        if (program->library[which] || (which == LIBRARY_STD && !may_need_std(program))) {
            continue;
        }
        const Package *core = program->library[LIBRARY_CORE];
        if (loading.own[which]) {
            if (!load(&loading, loading.own[which])) {
                return false;
            }
        } else if (!core || core->role == ROLE_EMBEDDED) {
            // The `std` that this compiler has is written for the `core` that it has.
            embed_library(&loading, which);
        }
    }
    assert(program->library[LIBRARY_CORE]);
    rank_packages(program);
    order_packages(program);
    take_workspaces(program, graph);
    return true;
}

bool report_errors(Program *program) {
    Buffer *out = &program->diagnostics;
    Workspace *ws = program->workspaces;
    for (Package *p = program->packages; p; p = p->next) {
        if (ws && p->workspace == ws) {
            report(&ws->manifest.syntax.problems, &ws->manifest.syntax.file, out);
            ws = ws->next;
        }
        report(&p->manifest.syntax.problems, &p->manifest.syntax.file, out);
        for (Module *m = p->modules; m; m = m->next) {
            if (m->syntax != &p->manifest.syntax) {
                report(&m->syntax->problems, &m->syntax->file, out);
            }
        }
    }
    return program_has_error(program);
}
