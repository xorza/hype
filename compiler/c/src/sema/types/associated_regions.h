#pragma once
#include "base/arena.h"
#include "regions.h"
#include "sema/program/ty.h"

SourceRegion mapped_region(Arena *scratch, SourceRegion source, Generics args);
