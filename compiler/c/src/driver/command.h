#pragma once

#include "source/text.h"
#include "target/platform.h"

typedef enum {
    COMMAND_NONE,
    COMMAND_CHECK,
    COMMAND_BUILD,
    COMMAND_RUN,
    COMMAND_TEST,
    COMMAND_BENCH,
    COMMAND_FMT,
    COMMAND_INTERPRET,
    COMMAND_SYNTAX
} CommandKind;

typedef enum { DUMP_NONE, DUMP_HIR, DUMP_MIR } Dump;
typedef struct {
    int count;
    char *const *values;
} ProgramArguments;
typedef struct {
    const char *only;
    uint32_t jobs, times;
    const uint64_t *seed;
} TestOptions;
typedef struct {
    const char *only, *against;
} BenchOptions;
typedef enum { FORMAT_WRITE, FORMAT_CHECK, FORMAT_STDIN } FormatMode;
typedef struct {
    CommandKind kind;
    const char *package;
    Target target;
    union {
        FormatMode format;
        Dump dump;
        const char *output;
        ProgramArguments arguments;
        struct {
            bool manifest;
            ProgramArguments files;
        } syntax;
        TestOptions tests;
        BenchOptions benches;
    } options;
} Command;

typedef enum { START_COMMAND, PRINT_ANSWER, BAD_USAGE, NO_HOST } CommandRead;

CommandRead command_parse(int argc, char **argv, Command *command, Buffer *out);
