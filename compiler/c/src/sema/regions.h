#pragma once
#include "mir.h"
#include "reflection.h"

typedef struct {
    const Parameter *parameter;
    size_t position;
} SourceRegion;

size_t region_count(Type type);
bool given_region(const Function *f, size_t position);
void signature_regions(Arena *arena, const Function *declared, Function *actual);
SourceRegion declared_region(Type pattern, Type type, size_t position, Generics args);
void derived_regions(Arena *arena, Type owner, Record *record, Expansion fields);
size_t field_region(Type owner, const Member *field, size_t position);
size_t place_region(const Projection *field, size_t position);
