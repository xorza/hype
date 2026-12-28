#pragma once
#include "manifest/manifest.h"
#include "target/platform.h"

typedef struct Module Module;
typedef struct Scope Scope;
struct Module {
    // The one of the file that is read, with the errors in it: `options` has the manifest's.
    Syntax *syntax;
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
struct Package {
    const char *folder, *real;
    Manifest manifest;
    Workspace *workspace;
    Module *modules;
    struct Function *entry;
    struct EffectUse *effect_uses;
    Import *imports;
    bool built, embedded, proven;
    size_t index;
    // How many packages the longest way from it goes through, `core` left out.
    size_t depth;
    Package *next, *following;
};
typedef struct {
    Arena *arena;
    Target target;
    Workspace *workspaces;
    Package *packages, *core, *first, *last;
    struct Taken *taken;
    size_t package_count;
    // What `driver/given.c` reads instead of the current folder.
    const struct Given *given;
    // What the driver counts of the disk.
    struct FileCounts *files;
    // The name of the package that `--proven` gives, or none.
    const char *proven;
    Buffer diagnostics;
} Program;

bool program_has_error(const Program *program);
// Whether its bodies are checked as they are reached, as all of them are right: those of the `core`
// that the compiler has, and of a dependency that is proven.
bool is_brought(const Package *package);
