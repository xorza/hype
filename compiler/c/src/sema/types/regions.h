#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"

typedef struct SourceRegion SourceRegion;
struct SourceRegion {
    const Parameter *parameter;
    size_t position;
    Type associated;
    SourceRegion *next;
};

typedef struct {
    bool invariant, hides;
    size_t outer;
    // The part of the type whose own it is: a reference, a struct, a `dyn`, or a `fn`.
    Type of;
} RegionInfo;

// The regions of a type stand in one order: its own first, where it is a reference, a `dyn`, a `fn`
// or a struct that writes one, and then those of its parts, one part after another. Of a `fn` those
// that each call gives alike take the place of its parts'.
size_t region_count(Type type);
// Where those of the part at `nth` start.
size_t part_start(Type type, size_t nth);
// Where those start that a `fn` gives alike, among those of `type`, which is, refers to or is a
// `Box` of one.
size_t given_start(Type type);
// A region by the part that it is in, or by its own type, where `nth` is `SIZE_MAX`.
typedef struct {
    size_t nth, position;
} RegionPart;
RegionPart region_part(Type type, size_t position);
// Those of what a function gives come first, then those of what it takes: where those of the part
// at `nth` start, and which part has the one at `position`.
size_t signature_start(const Function *f, size_t nth);
RegionPart signature_part(const Function *f, size_t position);
RegionInfo region_info(Type type, size_t position);
// Whether what a value of the parameter refers to outlives the region in any value of the type: it
// stands behind the reference, or for a struct's own region behind one of the struct's.
bool outlived_by_parameter(Type type, size_t position, const Parameter *p);
// Whether what is wrong with a type leaves unknown what a value of it refers to.
bool in_doubt(Type type);
// Whether a value of the type refers to something, whatever is in doubt of it.
bool surely_refers(Type type);
bool given_region(const Function *f, size_t position);
void signature_regions(Arena *arena, const Function *declared, Function *actual);
SourceRegion declared_region(Type pattern, Type type, size_t position);
void derived_regions(Arena *arena, Type owner, Record *record, Expansion fields);
SourceRegion field_regions(Arena *arena, Type owner, const Member *field, size_t position);

bool holds_reference(Type type);
