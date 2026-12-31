#include "graph.h"
#include "base/arena.h"
#include "files.h"
#include "folder.h"
#include "host.h"
#include "manifest/manifest.h"
#include "sema/program/program.h"
#include "source/text.h"
#include <assert.h>
#include <errno.h>
#include <string.h>

Workspace *graph_workspace(Graph *graph, Folder folder, Buffer *told) {
    for (WorkspaceNode *n = graph->workspaces; n; n = n->next) {
        if (!strcmp(n->workspace.folder.real, folder.real)) {
            return &n->workspace;
        }
    }
    const Files *files = graph->files;
    WorkspaceNode *node = NEW(files->arena, WorkspaceNode, 1);
    *node = (WorkspaceNode){.workspace.folder = folder, .next = graph->workspaces};
    Manifest *manifest = &node->workspace.manifest;
    if (source_read(files, file_in(files, &folder, "workspace.hon"), &manifest->syntax, told) !=
        SOURCE_READ) {
        return NULL;
    }
    read_manifest(manifest, WORKSPACE, NULL);
    graph->workspaces = node;
    return &node->workspace;
}

// Finds the workspace that lists the package in a folder: the nearest one, where that does or where
// nobody knows, as its file has an error. False where that cannot be read, which is told.
static bool workspace_of(Graph *graph, const Folder *folder, Workspace **workspace, Buffer *told) {
    const Files *files = graph->files;
    Arena *arena = files->arena;
    const char *above = folder->real;
    const size_t root = path_root(above).length;
    const char *written = folder->shown;
    for (;;) {
        const char *path = join(arena, above, "workspace.hon");
        const PathKind kind = source_kind(files, path);
        if (kind == PATH_ERROR) {
            return path_error(told, path, NULL);
        }
        if (kind != PATH_MISSING) {
            Workspace *found = graph_workspace(graph, folder_shown_as(files, written, above), told);
            if (!found) {
                return false;
            }
            const char *inner = folder->real + strlen(above);
            if (*inner == '/') {
                inner++;
            }
            if (found->manifest.state != MANIFEST_READ ||
                entry_find(found->manifest.members, *inner ? inner : ".")) {
                *workspace = found;
            }
            return true;
        }
        if (strlen(above) <= root) {
            return true;
        }
        above = folder_above(arena, above);
        written = join(arena, written, "..");
    }
}

// A folder with no `package.hon` may have a manifest of the form and the name before it. False
// where it has none.
static bool tell_old(const Files *files, const Folder *folder, Buffer *told) {
    static const char *const names[] = {"package.hype", "workspace.hype"};
    for (size_t i = 0; i < sizeof names / sizeof *names; i++) {
        const char *path = file_in(files, folder, names[i]);
        if (source_kind(files, path) == PATH_FILE) {
            path_error(
                told, path,
                ("a manifest is a `package.hon` or a `workspace.hon`, as "
                 "`Package(name: \"mona.game\")` or `Workspace(members: (game: \"game\"))`"));
            return true;
        }
    }
    return false;
}

static PackageNode *find_package(const Graph *graph, const Folder *folder) {
    for (PackageNode *n = graph->packages; n; n = n->next) {
        if (same_folder(&n->package.folder, folder)) {
            return n;
        }
    }
    return NULL;
}

static PackageNode *add_package(Graph *graph, Folder folder) {
    Arena *arena = graph->files->arena;
    PackageNode *node = NEW(arena, PackageNode, 1);
    *node = (PackageNode){.package.folder = folder, .unread.arena = arena, .next = graph->packages};
    graph->packages = node;
    return node;
}

// Reads the text of a manifest as that of a member of a workspace, or of none.
static void read_package_manifest(Manifest *manifest, const Workspace *workspace) {
    const Manifest *above = workspace ? &workspace->manifest : NULL;
    read_manifest(manifest, above ? MEMBER : PACKAGE,
                  above && above->state == MANIFEST_READ ? above : NULL);
}

PackageNode *graph_package(Graph *graph, Folder folder) {
    PackageNode *node = find_package(graph, &folder);
    if (node) {
        return node;
    }
    // One that leads to nothing is here from where it was reached.
    assert(folder.real);
    const Files *files = graph->files;
    node = add_package(graph, folder);
    Package *p = &node->package;
    const char *path = file_in(files, &folder, "package.hon");
    Buffer told = {.arena = files->arena};
    // The manifest first: a folder that is no package has none.
    const SourceRead read = source_read(files, path, &p->manifest.syntax, &told);
    if (read != SOURCE_READ) {
        if (read != SOURCE_MISSING || !tell_old(files, &folder, &node->unread)) {
            node->unread = told;
        }
        return node;
    }
    if (workspace_of(graph, &folder, &p->workspace, &node->unread)) {
        read_package_manifest(&p->manifest, p->workspace);
    }
    return node;
}

PackageNode *graph_reached(Graph *graph, const Folder *from, const char *path) {
    const Folder folder = folder_reached(graph->files, from, path);
    if (folder.real) {
        return graph_package(graph, folder);
    }
    const int saved = errno;
    PackageNode *node = find_package(graph, &folder);
    if (!node) {
        node = add_package(graph, folder);
        errno = saved;
        path_error(&node->unread, folder.shown, NULL);
    }
    return node;
}

// Reads the manifest of a member that nobody asked for yet, whose own workspace is not looked for.
// None where it has no manifest: who asks for it is told. False where that cannot be read.
static bool peek(const Graph *graph, const Workspace *workspace, const Folder *folder,
                 Manifest *manifest) {
    Buffer told = {.arena = graph->files->arena};
    switch (source_read(graph->files, file_in(graph->files, folder, "package.hon"),
                        &manifest->syntax, &told)) {
    case SOURCE_READ:
        read_package_manifest(manifest, workspace);
        return true;
    case SOURCE_MISSING:
        return true;
    case SOURCE_UNREADABLE:
        break;
    }
    append(graph->told, (Text){.data = told.data, .length = told.length});
    return false;
}

bool graph_library(Graph *graph, const Workspace *workspace, PackageNode *own[LIBRARY_COUNT]) {
    for (const Entry *m = workspace->manifest.members; m; m = m->next) {
        const Folder folder = folder_reached(graph->files, &workspace->folder, m->name);
        if (!folder.real) {
            continue;
        }
        const PackageNode *known = find_package(graph, &folder);
        Manifest manifest = {0};
        if (known) {
            manifest = known->package.manifest;
        } else if (!peek(graph, workspace, &folder, &manifest)) {
            return false;
        }
        // One that is wrong is none: who asks for it is told.
        const Library which =
            manifest.state == MANIFEST_READ ? library_named(manifest.name) : LIBRARY_NONE;
        if (which != LIBRARY_NONE && !own[which]) {
            own[which] = graph_package(graph, folder);
        }
    }
    return true;
}
