#pragma once
#include "host.h"
#include "metrics.h"
#include "program.h"
#include "sema/hir/hir.h"

enum { EXIT_USAGE = 2, STANDARD_OUTPUT = 1, STANDARD_ERROR = 2 };
typedef int (*Action)(Arena *arena, HostArguments args);
int drive(int argc, char **argv, Action action);
bool flush(Buffer *told);
// The packages that a command is asked for, of which it finds the others.
typedef struct {
    Graph *graph;
    const Request *requests;
    // The name of a dependency that is known to be right, or null.
    const char *proven;
} Asked;
// Reads and checks a program, and tells what is wrong with it. False where that is an error.
bool prepare(Checked *checked, const Asked *asked, Metrics *metrics);
// As `prepare`, of one that is to run, and lowers it to what does.
bool prepare_entry(Checked *checked, const Asked *asked, Metrics *metrics);
// Writes the executable of a program that `prepare_entry` found right.
bool write_program(Checked *checked, const char *path, Metrics *metrics);
