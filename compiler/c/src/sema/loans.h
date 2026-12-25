#pragma once
#include "paths.h"

typedef struct Origin Origin;
struct Origin {
    const Instruction *loan;
    const Binding *parameter;
    size_t region;
    bool inner;
    const Origin *next;
};

typedef struct Live Live;
struct Live {
    size_t slot;
    bool defined, incoming, outgoing;
    const Origin *origins;
    Live *next;
};
typedef struct LastUse LastUse;
struct LastUse {
    size_t slot;
    LastUse *next;
};
typedef struct {
    const Instruction *instruction;
    LastUse *ends;
    bool kept;
} Point;
typedef struct {
    Live *locals;
    Point *points;
    size_t count;
    bool pending, visited, destroying;
} Region;
typedef struct {
    const Origin *origins;
    size_t index;
} Value;
typedef struct {
    Arena *arena;
    Function *function;
    const Local **locals;
    Region *regions;
    Value *values;
    size_t *active, count;
    Syntax *syntax;
} Loans;

void liveness(Loans *loans, const Drop *drops);
void check_access(Loans *loans, const Instruction *i);
void check_store(Loans *loans, const Instruction *i, const Origin *origins);
