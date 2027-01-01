#pragma once
#include "source/text.h"
#include <stdio.h>

typedef enum { INPUT_OK, INPUT_IO, INPUT_SIZE, INPUT_UTF8 } InputError;
// Reads all that is left of a stream.
InputError read_stream(FILE *file, Buffer *out);
InputError read_bytes(const char *path, Buffer *out);
// What is wrong with a file that was read. Of `INPUT_IO` it is null, and `errno` says it.
const char *input_reason(InputError error);
