#pragma once
#include "sema/program/program.h"
#include "sema/program/ty.h"

void analyze_regions(Program *program);
bool must_close(Type type);
bool may_destroy(Type type);
