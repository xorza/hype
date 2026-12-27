#pragma once
#include "mir.h"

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
typedef struct {
    Path *path;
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
void check_loans(const Flow *paths);
void elaborate_drops(const Flow *flow);
