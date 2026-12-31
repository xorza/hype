#pragma once
#include "sema/program/checked.h"
#include "sema/program/lang.h"

// The functions of the library that the backend calls, which no source that is checked names.
enum { OF_BACKEND_COUNT = 15 };
extern const Lang of_backend[OF_BACKEND_COUNT];

void start_entries(Checked *checked);
