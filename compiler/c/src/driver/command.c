#include "command.h"

#include <string.h>

static bool command_kind(const char *word, CommandKind *kind) {
    if (strcmp(word, "check") == 0) {
        *kind = COMMAND_CHECK;
    } else if (strcmp(word, "build") == 0) {
        *kind = COMMAND_BUILD;
    } else if (strcmp(word, "interpret") == 0) {
        *kind = COMMAND_INTERPRET;
    } else if (strcmp(word, "help") == 0 || strcmp(word, "-h") == 0 ||
               strcmp(word, "--help") == 0) {
        *kind = COMMAND_HELP;
    } else {
        return false;
    }
    return true;
}

typedef enum { OPT_TARGET, OPT_DUMP, OPT_OUTPUT, OPT_INVALID } Option;

static Option option_of(CommandKind kind, const char *word) {
    if (kind != COMMAND_HELP && strcmp(word, "--target") == 0) {
        return OPT_TARGET;
    }
    if (kind == COMMAND_CHECK && strcmp(word, "--dump") == 0) {
        return OPT_DUMP;
    }
    if (kind == COMMAND_BUILD && strcmp(word, "--output") == 0) {
        return OPT_OUTPUT;
    }
    return OPT_INVALID;
}

Usage command_parse(int argc, char *const argv[], Command *command) {
    if (argc < 2) {
        return (Usage){.error = USAGE_NO_COMMAND};
    }
    *command = (Command){0};
    if (!command_kind(argv[1], &command->kind)) {
        return (Usage){USAGE_UNKNOWN_COMMAND, argv[1]};
    }
    if (command->kind == COMMAND_BUILD) {
        command->options.output = NULL;
    }
    if (command->kind == COMMAND_INTERPRET) {
        command->options.arguments.count = 0;
        command->options.arguments.values = NULL;
    }
    bool seen[OPT_INVALID] = {false};
    for (int i = 2; i < argc; ++i) {
        const char *const arg = argv[i];
        if (command->kind == COMMAND_INTERPRET && strcmp(arg, "--") == 0) {
            command->options.arguments.count = argc - i - 1;
            command->options.arguments.values = argv + i + 1;
            break;
        }
        if (arg[0] != '-') {
            if (command->kind == COMMAND_HELP || command->package != NULL) {
                return (Usage){USAGE_EXTRA_ARGUMENT, arg};
            }
            command->package = arg;
            continue;
        }
        const Option option = option_of(command->kind, arg);
        if (option == OPT_INVALID) {
            return (Usage){USAGE_UNKNOWN_OPTION, arg};
        }
        ++i;
        if (i == argc) {
            return (Usage){USAGE_MISSING_VALUE, arg};
        }
        const char *const value = argv[i];
        if (option == OPT_TARGET) {
            if (!target_parse(value, &command->target)) {
                return (Usage){USAGE_UNKNOWN_TARGET, value};
            }
        } else if (option == OPT_DUMP) {
            if (strcmp(value, "hir") == 0) {
                command->options.dump = DUMP_HIR;
            } else if (strcmp(value, "mir") == 0) {
                command->options.dump = DUMP_MIR;
            } else {
                return (Usage){USAGE_UNKNOWN_DUMP, value};
            }
        } else {
            command->options.output = value;
        }
        if (seen[option]) {
            return (Usage){USAGE_REPEATED_OPTION, arg};
        }
        seen[option] = true;
    }
    if (command->package == NULL) {
        command->package = ".";
    }
    if (command->kind != COMMAND_HELP && !seen[OPT_TARGET] && !host_target(&command->target)) {
        return (Usage){.error = USAGE_NO_HOST};
    }
    return (Usage){.error = USAGE_OK};
}
