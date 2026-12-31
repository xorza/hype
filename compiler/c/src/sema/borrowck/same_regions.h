#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/source.h"
#include "syntax/token.h"

// A region of one of the arguments that something is made or called with.
typedef struct {
    size_t argument, position;
} ArgumentRegion;
typedef struct RegionJoin RegionJoin;
struct RegionJoin {
    ArgumentRegion left, right;
    // Whether `right` is one with constant data, and `left` says nothing.
    bool constant;
    const RegionJoin *next;
};
// Which regions of the arguments are one, by the impls that the bounds of the parameters are met
// by.
typedef struct SameRegions {
    const RegionJoin *joins;
    // A bound that writes a reference, which stands for any, and is met for one alone.
    const Bound *narrow;
} SameRegions;

SameRegions same_regions(Arena *arena, Arena *scratch, Generics arguments);
// Of what `from` refers to, the first argument, and of the arguments of the `dyn` that `to` does.
SameRegions regions_erased(Arena *arena, Arena *scratch, Type from, Type to);
void tell_narrow(Syntax *s, Span at, const Bound *narrow, const Bound *declared);
// Holds what each impl gives for an associated type to the bounds of it that write a reference.
void check_associated_regions(const Checked *checked);
