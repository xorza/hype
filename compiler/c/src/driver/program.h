#pragma once
#include "command.h"
#include "manifest/manifest.h"

typedef struct Module Module;
struct Module {
    Syntax syntax;
    const char *name;
    const Node *root;
    Module *next;
};
typedef struct Package Package;
typedef struct Import Import;
struct Import {
    const char *name;
    Package *package;
    Import *next;
};
typedef struct Workspace Workspace;
struct Workspace {
    const char *folder;
    const char *real;
    Manifest manifest;
    Workspace *next;
};
struct Package {
    const char *folder, *real;
    Manifest manifest;
    Workspace *workspace;
    Module *modules;
    Import *imports;
    bool built;
    Package *next, *following;
};
typedef struct {
    Arena *arena;
    Target target;
    Workspace *workspaces;
    Package *packages, *core, *first, *last;
    Buffer diagnostics;
} Program;
typedef struct Request Request;
struct Request {
    const char *folder;
    Request *next;
};
const char *join(Arena *arena, const char *base, const char *part);
bool packages_for(Program *program, const Command *command, Request **out);
bool load_packages(Program *program, const Request *requests);
bool report_errors(Program *program);
