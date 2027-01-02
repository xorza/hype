#pragma once
#include "base/arena.h"
#include "source/text.h"
#include <stdio.h>

typedef enum { INPUT_OK, INPUT_IO, INPUT_SIZE, INPUT_UTF8 } InputError;
// Reads all that is left of a stream.
InputError read_stream(FILE *file, Buffer *out);
InputError read_bytes(const char *path, Buffer *out);
// Whether the file at `path` has more than `size` bytes, without reading these. One that can't be
// opened has not.
bool input_is_longer(Arena *arena, const char *path, long size);
// What is wrong with a file that was read. Of `INPUT_IO` it is null, and `errno` says it.
const char *input_reason(InputError error);
