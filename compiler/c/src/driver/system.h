#pragma once
#include "sema/storage.h"
typedef struct {
    Storage *storage;
    Program *program;
    Buffer *output;
} System;
bool answer_call(System *system_io, const Function *f, const Word *args, Word *result);
