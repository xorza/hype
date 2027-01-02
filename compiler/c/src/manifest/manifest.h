#pragma once
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

// The packages whose text is in the compiler: `core`, which every other one has and no manifest
// names, and `std`, which a manifest asks for by `std: Compiler`.
typedef enum { LIBRARY_NONE, LIBRARY_CORE, LIBRARY_STD, LIBRARY_COUNT } Library;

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
    Span name_span, executable_span, unsafe_span, allow_span, effects_span;
    // Where the name of `std: Compiler` is, of one that `uses_std`.
    Span std_span;
    // The name of the first of its `files`, of one that `has_files`.
    Span file_span;
    bool unsafe_code, windowed, uses_std, has_files;
    uint16_t macos;
    Dependency *dependencies;
    EffectList *effects;
    // Those of `std` are what `set_options` has of it, as no list of packages does.
    Entry *members, *allowed, *options, *std_options;
} Manifest;
typedef enum { WORKSPACE, PACKAGE, MEMBER } Standing;

// By what a package declares, as `hype.std`.
Library library_named(const char *name);
// By what a path starts with, as `std`.
Library library_labelled(Text label);
const char *library_name(Library library);
const char *library_label(Library library);
void read_manifest(Manifest *manifest, Standing standing, const Manifest *workspace);
bool unsafe_refused(const Manifest *manifest);
const Entry *entry_find(const Entry *entries, const char *name);
const EffectList *effect_list(const Manifest *manifest, const char *name);
