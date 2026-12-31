#pragma once
#include "base/arena.h"
#include "sema/program/program.h"
#include "source/source.h"
#include "syntax/token.h"

// A package that a file names something of. A path into its own starts with no label, as null.
typedef struct {
    const Package *package;
    const char *label;
} NamedPackage;
typedef struct {
    const NamedPackage *all;
    size_t count;
} NamedPackages;
// That of `from`, those of the library, and what its manifest states, in this order.
NamedPackages packages_named(const Module *from);

// As many as an error names.
#define BROUGHT_MAX 3
// The first few that a `use` may bring in, by their paths, each of which would do.
typedef struct {
    const char *paths[BROUGHT_MAX];
    size_t count;
} Brought;
// Adds `item` of `module`, or the module itself where it is null, where there is room for it.
void add_brought(Arena *arena, Brought *found, NamedPackage of, const Module *module,
                 const char *item);
// Tells of what is wrong at `at`, with the remark that a `use` of one of `found` brings it in.
void diagnose_brought(Syntax *s, Span at, const char *text, const Brought *found);
// Tells that nothing declares the name at `at` in the file of `here`, and which `use` would.
void not_declared(Module *here, const Token *at);
