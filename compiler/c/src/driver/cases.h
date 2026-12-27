#pragma once
#include "testing.h"

typedef struct {
    const Listed *listed;
    uint64_t seed, count;
    size_t width;
} Cases;

typedef struct {
    uint64_t number;
    const char *note;
    int problem;
} CaseFailure;

Cases cases_of(const Listed *listed, const TestOptions *options);
void start_test(Arena *arena, Child *child, const Cases *cases);
CaseFailure find_case(Arena *arena, const Cases *cases, Child *child, uint64_t *remaining_ns);
