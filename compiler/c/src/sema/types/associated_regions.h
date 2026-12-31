#pragma once
#include "base/arena.h"
#include "regions.h"
#include "sema/program/ty.h"

SourceRegion mapped_region(Arena *arena, SourceRegion source, Generics args);
