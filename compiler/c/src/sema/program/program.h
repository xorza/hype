#pragma once
#include "base/arena.h"
#include "manifest/manifest.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "target/platform.h"

typedef struct Module Module;
struct Module {
    // The one of the file that is read, with the errors in it: `options` has the manifest's.
    Syntax *syntax;
    const char *name;
    const Node *root;
    struct Scope *scope;
    // Its place among all of the program, in the order that the sources give.
    size_t index;
    Module *next;
};
// A file of a package's `assets/`, which its code may embed.
typedef struct Asset Asset;
struct Asset {
    // From `assets/` on, with a `/` between names.
    const char *path;
    Text bytes;
    // Where the program's constants hold the reference to it, or `SIZE_MAX` before something embeds
    // it: a file is written once.
    size_t stored;
    Asset *next;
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
    // It is of the library, with the text that the compiler has.
    ROLE_EMBEDDED
} PackageRole;
struct Package {
    Folder folder;
    Manifest manifest;
    Workspace *workspace;
    Module *modules;
    Asset *assets;
    struct Function *entry;
    struct EffectUse *effect_uses;
    Import *imports;
    PackageRole role;
    Library library;
    size_t index;
    // How many packages the longest way from it goes through.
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
    Package *packages, *first;
    // `core`, and `std` where the program has one.
    Package *library[LIBRARY_COUNT];
    // Whether `std` is read whatever the packages say, and whether, where it is not, something is
    // wrong by a name that it may have.
    bool reads_std, seeks_std;
    struct Taken *taken;
    size_t package_count;
    Buffer diagnostics;
} Program;

bool program_has_error(const Program *program);
// The file of `assets/` at `path`, or null.
Asset *asset_at(const Package *package, Text path);
// Whether its bodies are checked as they are reached, as an error in one would be of the compiler
// and not of the program: those of the library, where it is not asked for.
bool is_brought(const Package *package);
// The package of the library that a path of `from` starts in by `label`, or null: each of the two
// sees those that come before it.
Package *library_seen(const Program *program, const Package *from, Text label);
