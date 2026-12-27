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
typedef struct EffectList EffectList;
struct EffectList {
    const char *name;
    Span at;
    Entry *packages;
    EffectList *next;
};
enum { MACOS_MIN = 12 };
typedef struct {
    Syntax syntax;
    const char *missing;
    const char *name, *executable;
    Span name_span, executable_span, allow_span, effects_span;
    bool unsafe_code, windowed, parse_failed;
    uint16_t macos;
    Dependency *dependencies;
    EffectList *effects;
    Entry *members, *allowed, *options;
} Manifest;
typedef enum { WORKSPACE, PACKAGE, MEMBER } Standing;

bool read_manifest(Manifest *manifest, Standing standing, const Manifest *workspace);
bool manifest_valid(const Manifest *manifest);
bool unsafe_refused(const Manifest *manifest);
const Entry *entry_find(const Entry *entries, const char *name);
const EffectList *effect_list(const Manifest *manifest, const char *name);
