#pragma once
#include "base/arena.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"

typedef struct Path Path;
typedef struct Effect Effect;
struct Path {
    const Member *member;
    const Local *local;
    Path *inner, *sibling;
    size_t index, end;
    Effect *effects;
    size_t flag;
    bool flagged;
};
typedef struct {
    Path *path;
    bool exact;
} Found;

typedef enum { UNREACHED, EMPTY, FULL, CONDITIONAL } Holding;
static inline bool may_hold(Holding state) {
    return state == FULL || state == CONDITIONAL;
}
// What is dropped, and what each part of it may hold before that. A place that is no path, one
// behind a reference, holds what its nearest path does, the one state there is of it.
typedef struct {
    Found at;
    size_t count;
    Holding *states;
} Drop;
typedef struct {
    Arena *arena, *scratch;
    Function *function;
    Path **locals, **paths;
    size_t count;
    Drop *drops;
} Flow;

Path *inner_path(const Path *path, const Member *member);
Found find_path(Path *local, const Projection *field);
void collect_paths(Flow *flow);
bool may_drop(const Drop *drop);
