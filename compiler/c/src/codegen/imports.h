#pragma once
#include "codegen/reach.h"
#include "sema/program/checked.h"
#include "target/platform.h"

typedef struct {
    const char **names, **libraries;
    size_t count, library_count;
    size_t *by_index, *library;
} Imports;
const char *library_file(Target target, const char *library);
bool system_imports(const Checked *checked, const Reached *reached, Imports *api);
