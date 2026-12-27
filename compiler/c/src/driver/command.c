#include "command.h"
#include "program.h"

#include <string.h>

typedef enum {
    NO_OPTION,
    TARGET,
    DUMP,
    OUTPUT,
    ONLY_TEST,
    JOBS,
    SEED,
    TIMES,
    RERUN,
    ONLY_BENCH,
    AGAINST,
    AS_MANIFEST,
    CHECK_FORMAT,
    FROM_STDIN,
    HELP,
    VERSION,
    OPTION_COUNT
} Option;

typedef struct {
    const char *name, *value, *help;
} Named;
static const Named options[] = {
    [TARGET] = {"target", "arch-os",
                "What the program is compiled for, as aarch64-linux, or aarch64-linux-musl where "
                "the C library is musl: this machine where none is named"},
    [DUMP] = {"dump", "dump", NULL},
    [OUTPUT] = {"output", "path",
                "Where the executable is written: build/<target>/<name> in the package's folder, "
                "or its workspace's, where none is named"},
    [ONLY_TEST] =
        {"only", "text",
         "The tests to run: those whose name, as \"world.map: a row is read\", holds the text"},
    [JOBS] = {"jobs", "count",
              "How many run at once at most: no more run than this machine has processors"},
    [SEED] = {"seed", "number",
              "Where the numbers begin that a test's values and its random numbers are made of: at "
              "one of its own where none is given"},
    [TIMES] = {"times", "count",
               "How many times as many cases a test runs as its `@cases` states [default: 1]"},
    [RERUN] = {"rerun", NULL,
               "Run the tests too that passed before and that nothing has changed since"},
    [ONLY_BENCH] = {"only", "text", "The benches to run: those whose name holds the text"},
    [AGAINST] = {"against", "path",
                 "An executable of an older build, a copy of build/<target>/<name>.bench: its "
                 "benches run in turns with these, and what changed is told"},
    [CHECK_FORMAT] = {"check", NULL, "Write nothing, and fail where a file would change"},
    [FROM_STDIN] =
        {"stdin", NULL,
         "Format the text of the standard input to the standard output, with no package"},
    [AS_MANIFEST] = {"manifest", NULL, "Each is a manifest and no module"},
    [HELP] = {"help", NULL, "Print this text"},
    [VERSION] = {"version", NULL, "Print the version"},
};

typedef enum { SUBCOMMAND, PACKAGE_PATH, WITH_ARGUMENTS, FILES } Places;
typedef struct {
    const char *name, *says;
    Places places;
    Option named[OPTION_COUNT];
    bool hidden;
} CommandShape;

static const CommandShape commands[] = {
    [COMMAND_NONE] =
        {"", "The compiler of Hype, and its tools", SUBCOMMAND, {HELP, VERSION}, false},
    [COMMAND_CHECK] =
        {"check", "Report every error in a package", PACKAGE_PATH, {TARGET, DUMP, HELP}, false},
    [COMMAND_BUILD] = {"build",
                       "Compile a package's program to an executable",
                       PACKAGE_PATH,
                       {TARGET, OUTPUT, HELP},
                       false},
    [COMMAND_RUN] = {"run",
                     "Build a package's program for this machine and run it",
                     WITH_ARGUMENTS,
                     {HELP},
                     false},
    [COMMAND_TEST] = {"test",
                      "Run a package's tests on this machine",
                      PACKAGE_PATH,
                      {ONLY_TEST, JOBS, SEED, TIMES, RERUN, HELP},
                      false},
    [COMMAND_BENCH] = {"bench",
                       "Time a package's benches on this machine",
                       PACKAGE_PATH,
                       {ONLY_BENCH, AGAINST, HELP},
                       false},
    [COMMAND_FMT] = {"fmt",
                     "Write a package's files in the one style, and name those that change",
                     PACKAGE_PATH,
                     {CHECK_FORMAT, FROM_STDIN, HELP},
                     false},
    [COMMAND_INTERPRET] = {"interpret",
                           "Run a package's program in the compiler",
                           WITH_ARGUMENTS,
                           {TARGET, HELP},
                           true},
    [COMMAND_SYNTAX] = {"syntax",
                        "Print the tree of each file, after what is wrong with it",
                        FILES,
                        {AS_MANIFEST, HELP},
                        true},
};
enum { COMMAND_COUNT = sizeof(commands) / sizeof(commands[0]) };

static void version(Buffer *out) {
    write_string(out, "hype ");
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
        append(out, (Text){text, n});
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
    write_string(out, "\n\nUsage: hype");
    if (kind != COMMAND_NONE) {
        write_string(out, " ");
        write_string(out, shape->name);
    }
    write_string(out, " [options]");
    if (shape->places == SUBCOMMAND) {
        write_string(out, " <command>\n\nCommands:\n");
        size_t longest = 0;
        for (size_t i = 1; i < COMMAND_COUNT; ++i) {
            if (!commands[i].hidden && strlen(commands[i].name) > longest) {
                longest = strlen(commands[i].name);
            }
        }
        for (size_t i = 1; i < COMMAND_COUNT; ++i) {
            if (!commands[i].hidden) {
                row(out, commands[i].name, longest, commands[i].says);
            }
        }
    } else if (shape->places == FILES) {
        write_string(out, " [files]...\n\nArguments:\n  [files]...  The files\n");
    } else {
        const bool rest = shape->places == WITH_ARGUMENTS;
        write_string(out, rest ? " [package] [-- args...]" : " [package]");
        write_string(out, "\n\nArguments:\n");
        const size_t longest = strlen(rest ? "[-- args...]" : "[package]");
        row(out, "[package]", longest, "The package's folder: the current one where none is named");
        if (rest) {
            row(out, "[-- args...]", longest, "What the program is given");
        }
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
            out,
            "\nA package is a folder with a `package.hype` and a `src`. In the folder of a\n"
            "`workspace.hype` a command takes each package that it lists, and run the one that\n"
            "has a program.\n");
    }
}

typedef struct {
    CommandKind kind, error_in;
    const char *values[OPTION_COUNT];
    char **places;
    int count;
    ProgramArguments rest;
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
enum { NAME_LIMIT = 32, EDIT_LIMIT = 2 };
static size_t smaller(size_t a, size_t b) {
    return a < b ? a : b;
}
static size_t edits(const char *a, const char *b) {
    const size_t m = strlen(a), n = strlen(b);
    if (m > NAME_LIMIT || n > NAME_LIMIT) {
        return EDIT_LIMIT + 1;
    }
    size_t rows[3][NAME_LIMIT + 1];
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
    size_t best = EDIT_LIMIT + 1;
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

static bool choose(Line *line, const char *word) {
    if (line->kind != COMMAND_NONE) {
        extra(line, word);
        return false;
    }
    for (size_t i = 1; i < COMMAND_COUNT; ++i) {
        if (!strcmp(word, commands[i].name)) {
            line->kind = (CommandKind)i;
            return true;
        }
    }
    if (first_error(line)) {
        const char *known[COMMAND_COUNT];
        size_t count = 0;
        for (size_t i = 1; i < COMMAND_COUNT; ++i) {
            if (!commands[i].hidden) {
                known[count++] = commands[i].name;
            }
        }
        known[count++] = "help";
        unknown(line, word, "", known, count);
    }
    return false;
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
        const char *known[OPTION_COUNT];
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
    if (!options[option].value && value) {
        if (first_error(line)) {
            tell_option(line->out, option);
            write_string(line->out, " takes no value");
        }
    } else if (line->values[option]) {
        if (first_error(line)) {
            tell_option(line->out, option);
            write_string(line->out, " is given twice");
        }
    } else {
        line->values[option] = value ? value : "";
    }
}

static bool place(Line *line, char *word) {
    const Places places = commands[line->kind].places;
    if (places == SUBCOMMAND || (line->count && places != FILES)) {
        extra(line, word);
        return false;
    }
    line->places[line->count++] = word;
    return true;
}

// Help and version take precedence over a mistake earlier on the line.
static Option read_line(Line *line, int argc, char **argv) {
    for (int i = 1; i < argc; ++i) {
        char *arg = argv[i];
        if (!strcmp(arg, "--")) {
            ++i;
            if (commands[line->kind].places == WITH_ARGUMENTS) {
                line->rest = (ProgramArguments){argc - i, argv + i};
                break;
            }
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
            } else if (!strcmp(arg, "help")) {
                for (++i; i < argc; ++i) {
                    if (!is_option(argv[i]) && !choose(line, argv[i])) {
                        return NO_OPTION;
                    }
                }
                return HELP;
            } else {
                (void)choose(line, arg);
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
                unknown(line, copy_text(line->out->arena, (Text){arg + 1, end - 1}), "-", NULL, 0);
            }
            continue;
        }
        const char *name = arg + 2;
        const char *equals_at = strchr(name, '=');
        if (equals_at) {
            name = copy_text(line->out->arena, (Text){name, (size_t)(equals_at - name)});
        }
        const Option option = named(line, name);
        if (!option) {
            continue;
        }
        if (option == HELP || option == VERSION) {
            return option;
        }
        const char *value = equals_at ? equals_at + 1 : NULL;
        if (options[option].value && !value) {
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

static uint32_t count_of(Line *line, Option key, uint32_t fallback) {
    if (!line->values[key]) {
        return fallback;
    }
    uint64_t value = 0;
    if (!decimal_value(line->values[key], &value) || !value || value > UINT32_MAX) {
        invalid(line, key, "a number from 1 on");
        return fallback;
    }
    return (uint32_t)value;
}

static void read_command(Command *command, Line *line) {
    const char *const *values = line->values;
    command->kind = line->kind;
    command->package = line->count ? line->places[0] : ".";
    if (values[TARGET] && !target_parse(values[TARGET], &command->target)) {
        invalid(line, TARGET, "a target, as `aarch64-linux`");
    }
    switch (line->kind) {
    case COMMAND_NONE:
        (void)first_error(line);
        write_string(line->out, "no command");
        break;
    case COMMAND_CHECK:
        if (values[DUMP]) {
            if (!strcmp(values[DUMP], "hir")) {
                command->options.dump = DUMP_HIR;
            } else if (!strcmp(values[DUMP], "mir")) {
                command->options.dump = DUMP_MIR;
            } else {
                invalid(line, DUMP, "`hir` or `mir`");
            }
        }
        break;
    case COMMAND_BUILD:
        command->options.output = values[OUTPUT];
        break;
    case COMMAND_INTERPRET:
    case COMMAND_RUN:
        command->options.arguments = line->rest;
        break;
    case COMMAND_FMT:
        if (values[FROM_STDIN] && (values[CHECK_FORMAT] || line->count)) {
            if (first_error(line)) {
                write_string(line->out, "`--stdin` goes without ");
                quoted(line->out, values[CHECK_FORMAT] ? "--check" : command->package);
            }
        } else {
            command->options.format = values[FROM_STDIN]     ? FORMAT_STDIN
                                      : values[CHECK_FORMAT] ? FORMAT_CHECK
                                                             : FORMAT_WRITE;
        }
        break;
    case COMMAND_SYNTAX:
        command->options.syntax.files = (ProgramArguments){line->count, line->places};
        command->options.syntax.manifest = values[AS_MANIFEST] != NULL;
        break;
    case COMMAND_TEST: {
        TestOptions *tests = &command->options.tests;
        tests->only = values[ONLY_TEST];
        tests->jobs = count_of(line, JOBS, 0);
        if (values[SEED]) {
            uint64_t *seed = NEW(line->out->arena, uint64_t, 1);
            if (!decimal_value(values[SEED], seed)) {
                invalid(line, SEED, "a whole number from 0 to 18446744073709551615");
            }
            tests->seed = seed;
        }
        tests->times = count_of(line, TIMES, 1);
        break;
    }
    case COMMAND_BENCH:
        command->options.benches = (BenchOptions){values[ONLY_BENCH], values[AGAINST]};
        break;
    }
}

CommandRead command_parse(int argc, char **argv, Command *command, Buffer *out) {
    Line line = {.places = (char **)NEW(out->arena, char *, (size_t)argc), .out = out};
    // The interpreter exposes the host's raw arguments to the program under test.
    const bool interpreting = argc > 1 && !strcmp(argv[1], commands[COMMAND_INTERPRET].name);
    for (int i = 1; i < argc; ++i) {
        if (interpreting && !strcmp(argv[i], "--")) {
            break;
        }
        if (!utf8_valid((Text){argv[i], strlen(argv[i])})) {
            write_string(out, "error: argument ");
            decimal(out, (size_t)i);
            write_string(out, " is not UTF-8\nfor more: hype --help\n");
            return BAD_USAGE;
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
        write_string(out, "\nfor more: hype");
        if (line.error_in != COMMAND_NONE) {
            write_string(out, " ");
            write_string(out, commands[line.error_in].name);
        }
        write_string(out, " --help\n");
        return BAD_USAGE;
    }
    if (command->kind != COMMAND_SYNTAX && command->kind != COMMAND_FMT && !line.values[TARGET] &&
        !host_target(&command->target)) {
        write_string(out, "error: this machine is no target: `--target` names one\n");
        return NO_HOST;
    }
    return START_COMMAND;
}
