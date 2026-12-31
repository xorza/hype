#pragma once
#include "codegen/reach.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "target/platform.h"

// What the start and a panic call of the system, whose imports come first.
enum { EXIT_PROCESS, STD_HANDLE, WRITE_FILE };
enum { LIBC_START };
typedef enum { SYSTEM_EXIT, SYSTEM_WRITE, SYSTEM_EXIT_NOW } SystemCall;
typedef struct {
    const char **names, **libraries;
    size_t count, library_count;
    size_t *by_index, *library;
} Imports;
static inline bool external_function(const Function *f) {
    return !f->mir && f->intrinsic == NO_INTRINSIC;
}
// Whether the C library starts the program and calls it, which is so on Linux where one is linked.
static inline bool started_by_libc(Target target, const Imports *imports) {
    return target.os == OS_LINUX && imports->count;
}
size_t import_index(const Imports *imports, const Function *f);
const char *library_file(Target target, const char *library);
bool system_imports(const Checked *checked, const Reached *reached, Imports *api);
