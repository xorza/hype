#pragma once
#include "sema/check/reflection.h"
#include "sema/mir/mir.h"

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

void analyze_regions(Program *program);
RegionInfo region_info(Type type, size_t position);
bool own_region(Type type);
size_t region_count(Type type);
// Whether what is wrong with a type leaves unknown what a value of it refers to.
bool in_doubt(Type type);
// Whether a value of the type refers to something, whatever is in doubt of it.
bool surely_refers(Type type);
bool given_region(const Function *f, size_t position);
void signature_regions(Arena *arena, const Function *declared, Function *actual);
SourceRegion declared_region(Type pattern, Type type, size_t position);
SourceRegion mapped_region(Arena *arena, SourceRegion source, Generics args);
void derived_regions(Arena *arena, Type owner, Record *record, Expansion fields);
SourceRegion field_regions(Arena *arena, Type owner, const Member *field, size_t position);
