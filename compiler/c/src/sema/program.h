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
// As a reader is shown it, and its one path from the root, or null where there is no folder.
typedef struct {
    const char *shown, *real;
} Folder;
typedef struct Workspace Workspace;
struct Workspace {
    Folder folder;
    Manifest manifest;
    Import *shared;
    Workspace *next;
};
// What a package is in a program for.
typedef enum {
    ROLE_DEPENDENCY,
    // It is asked for, so all of it is checked.
    ROLE_BUILT,
    // The dependency that `--proven` names.
    ROLE_PROVEN,
    // The `core` that the compiler has.
    ROLE_EMBEDDED
} PackageRole;
struct Package {
    Folder folder;
    Manifest manifest;
    Workspace *workspace;
    Module *modules;
    struct Function *entry;
    struct EffectUse *effect_uses;
    Import *imports;
    PackageRole role;
    size_t index;
    // How many packages the longest way from it goes through, `core` left out.
    size_t depth;
    Package *next, *following;
};
typedef struct {
    Arena *arena;
    Target target;
    // Those that list a package of the program, in the order of the first that each lists.
    Workspace *workspaces;
    // In the order of their ranks by `next`, and by `following` from `first` on each after those
    // that it depends on.
    Package *packages, *core, *first;
    struct Taken *taken;
    size_t package_count;
    Buffer diagnostics;
} Program;

bool program_has_error(const Program *program);
// Whether its bodies are checked as they are reached, as all of them are right: those of the `core`
// that the compiler has, and of a dependency that is proven.
bool is_brought(const Package *package);
