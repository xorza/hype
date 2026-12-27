#pragma once
#include "source/text.h"
typedef enum { INPUT_OK, INPUT_IO, INPUT_SIZE, INPUT_UTF8 } InputError;
InputError read_standard_input(Buffer *out);
InputError read_text(const char *path, Buffer *out);
// What is wrong with a file that was read. Of `INPUT_IO` it is null, and `errno` says it.
const char *input_reason(InputError error);
