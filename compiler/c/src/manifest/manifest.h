#pragma once
#include "syntax/node.h"

typedef struct Entry Entry;
struct Entry {
    const char *name;
    const Node *value;
    Entry *next;
};
typedef struct Dependency Dependency;
struct Dependency {
    const char *name, *path;
    Span at;
    Entry *options;
    bool shared;
    Dependency *next;
};
typedef struct {
    Syntax syntax;
    const char *missing;
    const char *name, *executable;
    Span name_span, executable_span, allow_span;
    bool unsafe_code, parse_failed;
    Dependency *dependencies;
    Entry *members, *allowed, *options;
} Manifest;
typedef enum { WORKSPACE, PACKAGE, MEMBER } Standing;

bool read_manifest(Manifest *manifest, Standing standing, const Manifest *workspace);
bool manifest_valid(const Manifest *manifest);
bool unsafe_refused(const Manifest *manifest);
const Entry *entry_find(const Entry *entries, const char *name);
