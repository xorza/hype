#pragma once
#include "source/text.h"

enum { TURNS = 10 };
typedef struct {
    double times_ns[TURNS];
    uint64_t allocations, calls;
    size_t count;
} Series;
typedef struct {
    Series now, before;
    bool against;
} Samples;

void bench_report(Buffer *out, const Samples *samples);
