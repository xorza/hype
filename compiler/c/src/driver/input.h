#pragma once
#include "source/text.h"
typedef enum { INPUT_OK, INPUT_IO, INPUT_SIZE, INPUT_UTF8 } InputError;
InputError read_text(const char *path, Buffer *out);
