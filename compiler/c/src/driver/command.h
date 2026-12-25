#pragma once

#include "target/platform.h"

typedef enum { COMMAND_HELP, COMMAND_CHECK, COMMAND_BUILD, COMMAND_INTERPRET } CommandKind;
typedef enum { DUMP_NONE, DUMP_HIR, DUMP_MIR } Dump;
typedef struct {
    int count;
    char *const *values;
} ProgramArguments;
typedef struct {
    CommandKind kind;
    const char *package;
    Target target;
    union {
        Dump dump;
        const char *output;
        ProgramArguments arguments;
    } options;
} Command;

typedef enum {
    USAGE_OK,
    USAGE_NO_COMMAND,
    USAGE_UNKNOWN_COMMAND,
    USAGE_EXTRA_ARGUMENT,
    USAGE_UNKNOWN_OPTION,
    USAGE_MISSING_VALUE,
    USAGE_REPEATED_OPTION,
    USAGE_UNKNOWN_TARGET,
    USAGE_UNKNOWN_DUMP,
    USAGE_NO_HOST
} UsageError;

typedef struct {
    UsageError error;
    const char *argument;
} Usage;

Usage command_parse(int argc, char *const argv[], Command *command);
