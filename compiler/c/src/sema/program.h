#pragma once
#include "manifest/manifest.h"
#include "target/platform.h"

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
    const char *name, *path;
    Text source;
    Omitted *next;
};
struct Package {
    const char *folder, *real;
    Manifest manifest;
    Workspace *workspace;
    Module *modules;
    Omitted *omitted;
    struct Function *entry, *test_entry;
    struct Test *tests;
    size_t test_count;
    struct EffectUse *effect_uses;
    Import *imports;
    bool built, embedded;
    size_t index;
    Package *next, *following;
};
typedef enum { SHIPPED, TESTED, BENCHED, MODE_COUNT } BuildMode;
typedef struct {
    Arena *arena;
    Target target;
    BuildMode mode;
    Workspace *workspaces;
    Package *packages, *core, *first, *last;
    struct Taken *taken;
    size_t package_count;
    Buffer diagnostics;
} Program;
// What is said of a file that the bootstrap skips, as `omitted` finds.
#define LEFT_OUT "holds what the bootstrap leaves out"
const Omitted *module_omitted(const Package *package, const char *name);
