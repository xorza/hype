#pragma once
#include "base/arena.h"
#include "sema/program/ty.h"
#include "sema/types/regions.h"

SourceRegion mapped_region(Arena *scratch, SourceRegion source, Generics args);
