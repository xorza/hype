#pragma once
#include "host.h"
#include "program.h"
#include "sema/hir/hir.h"

enum { EXIT_USAGE = 2, STANDARD_OUTPUT = 1, STANDARD_ERROR = 2 };
typedef int (*Action)(Arena *arena, HostArguments args);
int drive(int argc, char **argv, Action action);
bool flush(Buffer *told);
bool prepare(Checked *checked, const Request *requests);
bool prepare_entry(Checked *checked, const Request *requests);
