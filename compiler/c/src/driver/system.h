#pragma once
#include "runtime.h"
#include "sema/storage.h"

typedef enum {
    IO_OK,
    IO_NOT_PERMITTED = 1,
    IO_NOT_FOUND = 2,
    IO_FAILED = 5,
    IO_BAD_FILE = 9,
    IO_NO_ACCESS = 13,
    IO_BAD_ADDRESS = 14,
    IO_EXISTS = 17,
    IO_NOT_FOLDER = 20,
    IO_IS_FOLDER = 21,
    IO_INVALID = 22,
    IO_TOO_MANY = 24,
    IO_NO_SPACE = 28,
    IO_PIPE = 32,
    IO_NO_MORE,
    IO_UNKNOWN
} CallError;
typedef struct FileSlot FileSlot;
typedef struct {
    Storage *storage;
    Program *program;
    ProgramArguments arguments;
    HostRuntime host;
    FileSlot *files;
    Arena scratch;
    char *room;
    CallError error;
    Word mac_error;
    uint32_t last_error;
    Buffer command_line, variables;
} System;

void start_system(System *io, Cells state);
void end_system(System *io);
bool answer_call(System *io, const Function *f, const Word *args, size_t arity, Word *result);
