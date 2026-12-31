#include "programs.h"
#include "base/arena.h"
#include "files.h"
#include "folder.h"
#include "graph.h"
#include "host.h"
#include "manifest/manifest.h"
#include "sema/program/program.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/token.h"
#include "target/platform.h"
#include <string.h>

// Whether the package in a folder has a module `main`, so a command takes it for a program. False
// where that cannot be told, which is.
static bool has_program(const Graph *graph, const Folder *folder, bool *has) {
    const char *path = file_in(graph->files, folder, "src/main.hype");
    const PathKind kind = source_kind(graph->files, path);
    *has = kind != PATH_MISSING;
    return kind != PATH_ERROR || path_error(graph->told, path, NULL);
}

static bool members_of(Graph *graph, const Workspace *ws, Request **requests) {
    Arena *arena = graph->files->arena;
    Request **tail = requests;
    for (const Entry *e = ws->manifest.members; e; e = e->next) {
        const PackageNode *node = graph_reached(graph, &ws->folder, e->name);
        const Folder folder = node->package.folder;
        // What cannot be read is told where it is needed.
        if (!node->unread.length &&
            (node->package.workspace != ws ||
             strcmp(folder.real, join(arena, ws->folder.real, e->name)) != 0)) {
            return path_error(graph->told, ws->manifest.syntax.file.path,
                              combine(arena, "the member `", e->name,
                                      "` is behind a link, or in a workspace of its own"));
        }
        *tail = NEW(arena, Request, 1);
        **tail = (Request){.folder = folder};
        tail = &(*tail)->next;
    }
    return true;
}

static bool several(const Graph *graph, const char *path, const Request *requests) {
    Buffer reason = {.arena = graph->files->arena};
    write_string(&reason, "several members have a program:");
    for (const Request *r = requests; r; r = r->next) {
        write_string(&reason, r == requests ? " `" : ", `");
        write_string(&reason, r->folder.shown);
        write_string(&reason, "`");
    }
    write_string(&reason, ": the command takes the folder of one");
    repeat(&reason, 0, 1);
    return path_error(graph->told, path, reason.data);
}

bool packages_for(Graph *graph, const char *path, Selection selection, Request **requests) {
    const Files *files = graph->files;
    Folder folder = {0};
    if (!folder_asked(files, path, &folder, graph->told)) {
        return false;
    }
    const char *file = file_in(files, &folder, "workspace.hon");
    const PathKind kind = source_kind(files, file);
    if (kind == PATH_ERROR) {
        return path_error(graph->told, file, NULL);
    }
    if (kind == PATH_MISSING) {
        *requests = NEW(files->arena, Request, 1);
        **requests = (Request){.folder = folder};
        return true;
    }
    Workspace *ws = graph_workspace(graph, folder, graph->told);
    if (!ws) {
        return false;
    }
    if (ws->manifest.state != MANIFEST_READ) {
        report(&ws->manifest.syntax.problems, &ws->manifest.syntax.file, graph->told);
        return false;
    }
    if (!members_of(graph, ws, requests)) {
        return false;
    }
    if (selection == ALL_PACKAGES) {
        return true;
    }
    Request *own = NULL;
    for (Request **at = requests; *at;) {
        Request *r = *at;
        bool has = false;
        if (!has_program(graph, &r->folder, &has)) {
            return false;
        }
        if (!has) {
            *at = r->next;
            continue;
        }
        if (r->folder.real && !strcmp(r->folder.real, ws->folder.real)) {
            own = r;
        }
        at = &r->next;
    }
    if (!*requests) {
        return path_error(graph->told, file, "no member has a `src/main.hype`");
    }
    if (selection == ONE_PROGRAM && (*requests)->next) {
        // The one in the workspace's own folder comes before the other members.
        if (!own) {
            return several(graph, file, *requests);
        }
        own->next = NULL;
        *requests = own;
    }
    return true;
}

static const char *executable_name(const Manifest *manifest) {
    return manifest->executable ? manifest->executable : strchr(manifest->name, '.') + 1;
}

static bool is_alone(Graph *graph, const Package *package, const char *name) {
    const Workspace *ws = package->workspace;
    for (const Entry *member = ws->manifest.members; member; member = member->next) {
        const Package *other = &graph_reached(graph, &ws->folder, member->name)->package;
        // What is wrong with another is told where that is built.
        if (other == package || other->manifest.state != MANIFEST_READ ||
            strcmp(executable_name(&other->manifest), name) != 0) {
            continue;
        }
        bool has = false;
        if (!has_program(graph, &other->folder, &has)) {
            return false;
        }
        if (has) {
            Buffer reason = {.arena = graph->files->arena};
            write_string(&reason, "the executables of `");
            write_string(&reason, package->manifest.name);
            write_string(&reason, "` and `");
            write_string(&reason, other->manifest.name);
            write_string(&reason, "` are both `");
            write_string(&reason, name);
            write_string(&reason, "`: an `executable` in the manifest of one names it another way");
            repeat(&reason, 0, 1);
            return path_error(graph->told, ws->manifest.syntax.file.path, reason.data);
        }
    }
    return true;
}

const char *destination(Graph *graph, const Package *package, Target target) {
    Arena *arena = graph->files->arena;
    const Workspace *ws = package->workspace;
    const char *folder = ws ? ws->folder.shown : package->folder.shown;
    const char *name = executable_name(&package->manifest);
    if (ws && !is_alone(graph, package, name)) {
        return NULL;
    }
    if (target.os == OS_WINDOWS) {
        name = combine(arena, name, ".exe", "");
    }
    const char *place = combine(arena, target_arch_name(target.arch), "-",
                                target.libc == MUSL ? "linux-musl" : target_os_name(target.os));
    return join(arena, join(arena, join(arena, folder, "build"), place), name);
}
