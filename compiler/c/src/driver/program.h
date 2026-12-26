#pragma once
#include "command.h"
#include "manifest/manifest.h"

typedef struct Module Module;
typedef struct Scope Scope;
struct Module {
    // The one of the file that is read, with the errors in it: `options` has the manifest's.
    Syntax *syntax;
    Text source;
    const char *name;
    const Node *root;
    Scope *scope;
    // Its place among all of the program, in the order that the sources give.
    size_t index;
    Module *next;
};
typedef struct Package Package;
typedef struct Import Import;
struct Import {
    const Dependency *dependency;
    Package *package;
    Import *next;
};
typedef struct Workspace Workspace;
struct Workspace {
    const char *folder;
    const char *real;
    Manifest manifest;
    Import *shared;
    Workspace *next;
};
typedef struct Omitted Omitted;
struct Omitted {
    const char *name;
    Text source;
    Omitted *next;
};
struct Package {
    const char *folder, *real;
    Manifest manifest;
    Workspace *workspace;
    Module *modules;
    Omitted *omitted;
    struct Function *entry;
    Import *imports;
    bool built, embedded;
    size_t index;
    Package *next, *following;
};
typedef struct {
    Arena *arena;
    Target target;
    Workspace *workspaces;
    Package *packages, *core, *first, *last;
    size_t package_count;
    Buffer diagnostics;
} Program;
typedef struct Request Request;
struct Request {
    const char *folder;
    Request *next;
};
const char *join(Arena *arena, const char *base, const char *part);
bool packages_for(Program *program, const Command *command, Request **out);
const char *destination(Program *program, const Package *package);
// What is said of a file that the bootstrap skips, as `omitted` finds.
#define LEFT_OUT "holds what the bootstrap leaves out"
bool module_omitted(const Package *package, const char *name);
Module **module_add(Module **tail, Syntax syntax, const char *name, Text source);
void append_package(Program *program, Package *p);
bool order_packages(Program *program);
void embed_core(Program *program);
bool load_packages(Program *program, const Request *requests);
bool report_errors(Program *program);
