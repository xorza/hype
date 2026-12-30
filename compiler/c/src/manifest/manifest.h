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
    Span at, value_at;
    Entry *options;
    bool shared;
    Dependency *next;
};
typedef struct EffectList EffectList;
struct EffectList {
    const char *name;
    Span at;
    Entry *packages;
    EffectList *next;
};
enum { MACOS_MIN = 12 };
typedef enum {
    // It has an error of syntax, or is not read.
    MANIFEST_UNPARSED,
    // It states something wrong, so it states nothing.
    MANIFEST_WRONG,
    MANIFEST_READ
} ManifestState;
typedef struct {
    Syntax syntax;
    // Set as it is read, so an error that is found in it later leaves what it states.
    ManifestState state;
    const char *name, *executable;
    Span name_span, executable_span, allow_span, effects_span;
    bool unsafe_code, windowed;
    uint16_t macos;
    Dependency *dependencies;
    EffectList *effects;
    Entry *members, *allowed, *options;
} Manifest;
typedef enum { WORKSPACE, PACKAGE, MEMBER } Standing;

void read_manifest(Manifest *manifest, Standing standing, const Manifest *workspace);
bool unsafe_refused(const Manifest *manifest);
const Entry *entry_find(const Entry *entries, const char *name);
const EffectList *effect_list(const Manifest *manifest, const char *name);
