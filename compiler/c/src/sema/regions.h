#pragma once
#include "mir.h"

typedef struct {
    const Parameter *parameter;
    size_t position;
} SourceRegion;

size_t region_count(Type type);
SourceRegion declared_region(Type pattern, Type type, size_t position, Generics args);
size_t field_region(Type owner, const Member *field, size_t position);
size_t place_region(const Projection *field, size_t position);
