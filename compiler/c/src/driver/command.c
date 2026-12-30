#include "command.h"
#include "program.h"

#include <string.h>

typedef enum {
    NO_OPTION,
    TARGET,
    DUMP,
    GIVEN,
    METRICS,
    PROVEN,
    OUTPUT,
    HELP,
    VERSION,
    OPTION_COUNT
} Option;

typedef struct {
    const char *name, *value, *help;
} Named;
static const Named options[] = {
    [TARGET] =
        {.name = "target",
         .value = "arch-os",
         .help = "What the program is compiled for, as aarch64-linux, or aarch64-linux-musl where "
                 "the C library is musl: this machine where none is named"},
    [DUMP] = {.name = "dump", .value = "dump", .help = NULL},
    [GIVEN] = {.name = "stdin", .value = NULL, .help = NULL},
    [METRICS] = {.name = "metrics", .value = NULL, .help = NULL},
    [PROVEN] = {.name = "proven", .value = "package", .help = NULL},
    [OUTPUT] =
        {.name = "output",
         .value = "path",
         .help = "Where the executable is written: build/<target>/<name> in the package's folder, "
                 "or its workspace's, where none is named"},
    [HELP] = {.name = "help", .value = NULL, .help = "Print this text"},
    [VERSION] = {.name = "version", .value = NULL, .help = "Print the version"},
};

typedef struct {
    const char *name, *says;
    Option named[OPTION_COUNT];
} CommandShape;

static const CommandShape commands[] = {
    [COMMAND_NONE] = {.name = "", .says = "The C compiler for Hype", .named = {HELP, VERSION}},
    [COMMAND_CHECK] = {.name = "check",
                       .says = "Report every error in a package",
                       .named = {TARGET, DUMP, GIVEN, METRICS, PROVEN, HELP}},
    [COMMAND_BUILD] = {.name = "build",
                       .says = "Compile a package's program to an executable",
                       .named = {TARGET, METRICS, PROVEN, OUTPUT, HELP}},
};
enum { COMMAND_COUNT = sizeof(commands) / sizeof(commands[0]) };

static void version(Buffer *out) {
    write_string(out, "bootstrap-c ");
    append(out, core_version());
    write_string(out, "\n");
}

static void words(Buffer *out, const char *text, size_t column) {
    size_t at = column;
    while (*text) {
        const size_t n = strcspn(text, " ");
        if (at != column && at + n + 1 > 80) {
            write_string(out, "\n");
            repeat(out, ' ', column);
            at = column;
        }
        if (at != column) {
            write_string(out, " ");
            ++at;
        }
        append(out, (Text){.data = text, .length = n});
        at += n;
        text += n;
        if (*text) {
            ++text;
        }
    }
    write_string(out, "\n");
}

static void row(Buffer *out, const char *name, size_t longest, const char *about) {
    write_string(out, "  ");
    write_string(out, name);
    repeat(out, ' ', longest + 2 - strlen(name));
    words(out, about, longest + 4);
}

static void option_name(Buffer *out, Option option) {
    const Named part = options[option];
    write_string(out, "--");
    write_string(out, part.name);
    if (part.value) {
        write_string(out, " <");
        write_string(out, part.value);
        write_string(out, ">");
    }
}

static void help(Buffer *out, CommandKind kind) {
    const CommandShape *shape = &commands[kind];
    if (kind == COMMAND_NONE) {
        version(out);
    }
    write_string(out, shape->says);
    write_string(out, "\n\nUsage: bootstrap-c");
    if (kind != COMMAND_NONE) {
        write_string(out, " ");
        write_string(out, shape->name);
    }
    write_string(out, " [options]");
    if (kind == COMMAND_NONE) {
        write_string(out, " <command>\n\nCommands:\n");
        size_t longest = 0;
        for (size_t i = 1; i < COMMAND_COUNT; ++i) {
            if (strlen(commands[i].name) > longest) {
                longest = strlen(commands[i].name);
            }
        }
        for (size_t i = 1; i < COMMAND_COUNT; ++i) {
            row(out, commands[i].name, longest, commands[i].says);
        }
    } else {
        write_string(out, " [package]\n\nArguments:\n");
        row(out, "[package]", strlen("[package]"),
            "The package's folder: the current one where none is named");
    }
    write_string(out, "\nOptions:\n");
    size_t longest = 0;
    const char *names[OPTION_COUNT] = {NULL};
    for (const Option *at = shape->named; *at; ++at) {
        if (!options[*at].help) {
            continue;
        }
        Buffer name = {.arena = out->arena};
        write_string(&name, *at == HELP ? "-h, " : "    ");
        option_name(&name, *at);
        if (name.length > longest) {
            longest = name.length;
        }
        repeat(&name, 0, 1);
        names[*at] = name.data;
    }
    for (const Option *at = shape->named; *at; ++at) {
        if (names[*at]) {
            row(out, names[*at], longest, options[*at].help);
        }
    }
    if (kind == COMMAND_NONE) {
        write_string(
            out, "\nA package is a folder with a `package.hon` and a `src`. In the folder of a\n"
                 "`workspace.hon`, check takes every member and build takes every program.\n");
    }
}

typedef struct {
    CommandKind kind, error_in;
    const char *values[OPTION_COUNT];
    const char *package;
    Buffer *out;
} Line;

static bool is_option(const char *arg) {
    return arg[0] == '-' && arg[1] && arg[1] != '.' && !(arg[1] >= '0' && arg[1] <= '9');
}

static bool first_error(Line *line) {
    if (line->out->length) {
        return false;
    }
    line->error_in = line->kind;
    write_string(line->out, "error: ");
    return true;
}

static void quoted(Buffer *out, const char *text) {
    write_string(out, "`");
    write_string(out, text);
    write_string(out, "`");
}

static void extra(Line *line, const char *arg) {
    if (first_error(line)) {
        write_string(line->out, "one argument too many: ");
        quoted(line->out, arg);
    }
}

// Optimal string alignment, with the bounds of `args.name.nearest`.
enum { NAME_LEN_MAX = 32, EDITS_MAX = 2 };
static size_t smaller(size_t a, size_t b) {
    return a < b ? a : b;
}
static size_t edits(const char *a, const char *b) {
    const size_t m = strlen(a), n = strlen(b);
    if (m > NAME_LEN_MAX || n > NAME_LEN_MAX) {
        return EDITS_MAX + 1;
    }
    size_t rows[3][NAME_LEN_MAX + 1] = {0};
    for (size_t j = 0; j <= n; ++j) {
        rows[0][j] = j;
    }
    for (size_t i = 1; i <= m; ++i) {
        size_t *next = rows[i % 3];
        const size_t *last = rows[(i - 1) % 3];
        next[0] = i;
        for (size_t j = 1; j <= n; ++j) {
            const size_t changed = last[j - 1] + (a[i - 1] != b[j - 1]);
            next[j] = smaller(changed, smaller(last[j], next[j - 1]) + 1);
            if (i >= 2 && j >= 2 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1]) {
                next[j] = smaller(next[j], rows[(i - 2) % 3][j - 2] + 1);
            }
        }
    }
    return rows[m % 3][n];
}

static void unknown(Line *line, const char *name, const char *prefix, const char *const *known,
                    size_t count) {
    Buffer *out = line->out;
    write_string(out, *prefix ? "no option `" : "no command `");
    write_string(out, prefix);
    write_string(out, name);
    write_string(out, "`");
    size_t best = EDITS_MAX + 1;
    const char *near = NULL;
    for (size_t i = 0; i < count; ++i) {
        const size_t steps = edits(name, known[i]);
        if (steps < best && steps * 3 <= strlen(known[i])) {
            near = known[i];
            best = steps;
        }
    }
    if (near) {
        write_string(out, ": `");
        write_string(out, prefix);
        write_string(out, near);
        write_string(out, "` is one");
    }
}

static void choose(Line *line, const char *word) {
    for (size_t i = 1; i < COMMAND_COUNT; ++i) {
        if (!strcmp(word, commands[i].name)) {
            line->kind = (CommandKind)i;
            return;
        }
    }
    if (first_error(line)) {
        const char *known[COMMAND_COUNT] = {0};
        size_t count = 0;
        for (size_t i = 1; i < COMMAND_COUNT; ++i) {
            known[count++] = commands[i].name;
        }
        unknown(line, word, "", known, count);
    }
}

static Option named(Line *line, const char *name) {
    if (!strcmp(name, "version")) {
        return VERSION;
    }
    const Option *parts = commands[line->kind].named;
    for (const Option *p = parts; *p; ++p) {
        if (!strcmp(name, options[*p].name)) {
            return *p;
        }
    }
    if (first_error(line)) {
        const char *known[OPTION_COUNT] = {0};
        size_t count = 0;
        for (const Option *p = parts; *p; ++p) {
            if (options[*p].help) {
                known[count++] = options[*p].name;
            }
        }
        if (line->kind != COMMAND_NONE) {
            known[count++] = options[VERSION].name;
        }
        unknown(line, name, "--", known, count);
    }
    return NO_OPTION;
}

static void tell_option(Buffer *out, Option option) {
    write_string(out, "`--");
    write_string(out, options[option].name);
    write_string(out, "`");
}

static void missing(Line *line, Option option, const char *next) {
    if (first_error(line)) {
        Buffer *out = line->out;
        tell_option(out, option);
        write_string(out, " takes a value, `");
        option_name(out, option);
        write_string(out, "`");
        if (next && strcmp(next, "--") != 0) {
            write_string(out, ": ");
            quoted(out, next);
            write_string(out, " is given to it by `=`");
        }
    }
}

static void give(Line *line, Option option, const char *value) {
    if (line->values[option]) {
        if (first_error(line)) {
            tell_option(line->out, option);
            write_string(line->out, " is given twice");
        }
    } else {
        line->values[option] = value;
    }
}

static bool place(Line *line, char *word) {
    if (line->kind == COMMAND_NONE || line->package) {
        extra(line, word);
        return false;
    }
    line->package = word;
    return true;
}

// Help and version take precedence over a mistake earlier on the line.
static Option read_line(Line *line, int argc, char **argv) {
    for (int i = 1; i < argc; ++i) {
        char *arg = argv[i];
        if (!strcmp(arg, "--")) {
            ++i;
            for (; i < argc; ++i) {
                if (!place(line, argv[i])) {
                    break;
                }
            }
            if (i == argc) {
                break;
            }
            continue;
        }
        if (!is_option(arg)) {
            if (line->kind != COMMAND_NONE) {
                (void)place(line, arg);
            } else {
                choose(line, arg);
            }
            continue;
        }
        if (arg[1] != '-') {
            if (arg[1] == 'h') {
                return HELP;
            }
            if (first_error(line)) {
                size_t end = 1;
                (void)scalar(arg, &end);
                unknown(line,
                        copy_text(line->out->arena, (Text){.data = arg + 1, .length = end - 1}),
                        "-", NULL, 0);
            }
            continue;
        }
        const char *name = arg + 2;
        const char *equals_at = strchr(name, '=');
        if (equals_at) {
            name = copy_text(line->out->arena,
                             (Text){.data = name, .length = (size_t)(equals_at - name)});
        }
        const Option option = named(line, name);
        if (!option) {
            continue;
        }
        if (option == HELP || option == VERSION) {
            return option;
        }
        const char *value = equals_at ? equals_at + 1 : NULL;
        if (!options[option].value) {
            if (!value) {
                give(line, option, name);
            } else if (first_error(line)) {
                tell_option(line->out, option);
                write_string(line->out, " takes no value");
            }
            continue;
        }
        if (!value) {
            if (i + 1 == argc) {
                missing(line, option, NULL);
                break;
            }
            const char *next = argv[i + 1];
            if (is_option(next)) {
                missing(line, option, next);
                continue;
            }
            value = next;
            ++i;
        }
        give(line, option, value);
    }
    return NO_OPTION;
}

static void invalid(Line *line, Option key, const char *takes) {
    if (first_error(line)) {
        tell_option(line->out, key);
        write_string(line->out, " takes ");
        write_string(line->out, takes);
        write_string(line->out, ", not ");
        quoted(line->out, line->values[key]);
    }
}

static void read_command(Command *command, Line *line) {
    const char *const *values = line->values;
    command->kind = line->kind;
    command->package = line->package ? line->package : ".";
    command->is_measured = values[METRICS] != NULL;
    command->proven = values[PROVEN];
    if (values[TARGET] && !target_parse(values[TARGET], &command->target)) {
        invalid(line, TARGET, "a target, as `aarch64-linux`");
    }
    switch (line->kind) {
    case COMMAND_NONE:
        (void)first_error(line);
        write_string(line->out, "no command");
        break;
    case COMMAND_CHECK:
        command->options.check.is_given = values[GIVEN] != NULL;
        if (values[DUMP]) {
            if (!strcmp(values[DUMP], "hir")) {
                command->options.check.dump = DUMP_HIR;
            } else if (!strcmp(values[DUMP], "mir")) {
                command->options.check.dump = DUMP_MIR;
            } else {
                invalid(line, DUMP, "`hir` or `mir`");
            }
        }
        break;
    case COMMAND_BUILD:
        command->options.output = values[OUTPUT];
        break;
    }
}

static CommandRead bad_usage(Buffer *out, CommandKind about) {
    write_string(out, "\nfor more: bootstrap-c");
    if (about != COMMAND_NONE) {
        write_string(out, " ");
        write_string(out, commands[about].name);
    }
    write_string(out, " --help\n");
    return BAD_USAGE;
}

CommandRead command_parse(int argc, char **argv, Command *command, Buffer *out) {
    Line line = {.out = out};
    for (int i = 1; i < argc; ++i) {
        if (!utf8_valid((Text){.data = argv[i], .length = strlen(argv[i])})) {
            write_string(out, "error: argument ");
            decimal(out, (size_t)i);
            write_string(out, " is not UTF-8");
            return bad_usage(out, COMMAND_NONE);
        }
    }
    const Option stop = read_line(&line, argc, argv);
    if (stop != NO_OPTION) {
        out->length = 0;
        if (stop == VERSION) {
            version(out);
        } else {
            help(out, line.kind);
        }
        return PRINT_ANSWER;
    }
    if (!out->length) {
        *command = (Command){0};
        read_command(command, &line);
    }
    if (out->length) {
        return bad_usage(out, line.error_in);
    }
    if (!line.values[TARGET] && !host_target(&command->target)) {
        write_string(out, "error: this machine is no target: `--target` names one\n");
        return NO_HOST;
    }
    return START_COMMAND;
}
