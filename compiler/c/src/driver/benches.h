#pragma once
#include "testing.h"

typedef struct OlderBuild OlderBuild;
OlderBuild *read_older(Program *program, const BenchOptions *options, const Listed *list,
                       size_t count, bool qualified);
int run_benches(Program *program, const OlderBuild *older, const Listed *list, size_t count);
