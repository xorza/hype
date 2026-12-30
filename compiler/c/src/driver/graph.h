#pragma once
#include "folder.h"
#include "manifest/manifest.h"

// The packages that a command may need and their workspaces, by their manifests alone: each folder
// has one place here, however many paths lead to it, and its manifest is read once.

typedef struct PackageNode PackageNode;
struct PackageNode {
    Package package;
    // What is told of one whose manifest cannot be read, once somebody needs it.
    Buffer unread;
    // The program has its files.
    bool loaded;
    PackageNode *next;
};
typedef struct WorkspaceNode WorkspaceNode;
struct WorkspaceNode {
    Workspace workspace;
    WorkspaceNode *next;
};
typedef struct {
    const Files *files;
    // What cannot be read and nobody goes on without.
    Buffer *told;
    WorkspaceNode *workspaces;
    PackageNode *packages;
} Graph;

// The package in a folder.
PackageNode *graph_package(Graph *graph, Folder folder);
// The package that `path`, written in a file of `from`, leads to.
PackageNode *graph_reached(Graph *graph, const Folder *from, const char *path);
// The workspace whose file is in a folder. Null where that cannot be read, which is `told`.
Workspace *graph_workspace(Graph *graph, Folder folder, Buffer *told);
// Finds the member of that name, or null, before a source of any is read. False where the manifest
// of one before it cannot be read, which is told.
bool graph_own(Graph *graph, const Workspace *workspace, const char *name, PackageNode **own);
