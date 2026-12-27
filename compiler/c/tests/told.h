#pragma once
#include "driver/input.h"
// Says what is wrong with a file, by `errno` where nothing was read or written.
void tell(const char *path, InputError error);
