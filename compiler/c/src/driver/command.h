#pragma once

#include "source/text.h"
#include "target/platform.h"

typedef enum { COMMAND_NONE, COMMAND_CHECK, COMMAND_BUILD } CommandKind;

typedef enum { DUMP_NONE, DUMP_HIR, DUMP_MIR } Dump;
typedef struct {
    CommandKind kind;
    const char *package;
    Target target;
    // How long each stage took is told.
    bool is_timed;
    // The name of a package that is right where it is a dependency.
    const char *proven;
    union {
        struct {
            Dump dump;
            // The files of the current folder are those of the standard input.
            bool is_given;
        } check;
        const char *output;
    } options;
} Command;

typedef enum { START_COMMAND, PRINT_ANSWER, BAD_USAGE, NO_HOST } CommandRead;

CommandRead command_parse(int argc, char **argv, Command *command, Buffer *out);
