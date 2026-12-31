#pragma once
#include "sema/program/checked.h"
#include "sema/program/lang.h"

// The functions of the library that the backend calls, which no source that is checked names.
enum { OF_BACKEND_COUNT = 15 };
extern const Lang of_backend[OF_BACKEND_COUNT];

void start_entries(Checked *checked);
// What runs `f`, the function of a `comptime` value that returns a `Result`: it gives what an `Ok`
// holds, and an `Err` is told by the library.
Function *start_fallible(Checked *checked, Function *f);
