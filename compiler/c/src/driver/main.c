#include "codegen/image.h"
#include "host.h"
#include "prepare.h"
#include "program.h"
#include "system.h"
#include <errno.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { EXIT_USAGE = 2 };
// For what walks a tree, which calls itself for each of its `HEIGHT_MAX` levels.
enum { STACK_SIZE = 1024 * 1024 * 1024 };

static const char usage[] =
    "Usage: bootstrap-c <command> [package] [options] [-- arguments]\n"
    "\n"
    "Commands:\n"
    "  check        Report every error in a package\n"
    "  interpret    Run a package's program in the compiler\n"
    "  build        Compile a package's program to an executable\n"
    "  help         Print this text\n"
    "\n"
    "Options of check, interpret and build:\n"
    "  --target <arch>-<os>    What the program is compiled for, as aarch64-linux: this machine\n"
    "                          where none is named\n"
    "\n"
    "Options of build:\n"
    "  --output <path>         Where the executable is written: build/<target>/<name> in the\n"
    "                          package's folder, or its workspace's, where none is named\n"
    "\n"
    "What follows `--` goes to the program that interpret runs.\n"
    "\n"
    "A package is a folder with a `package.hype` and a `src`: the current folder where none is "
    "named.\n"
    "In the folder of a `workspace.hype`, a command takes each package it lists; interpret takes "
    "the one\n"
    "that has a program.\n";

static int usage_error(Usage issue) {
    const char *const arg = issue.argument;
    int written = 0;
    switch (issue.error) {
    case USAGE_NO_COMMAND:
        written = fputs("error: no command\n\n", stderr);
        break;
    case USAGE_UNKNOWN_COMMAND:
        written = fprintf(stderr, "error: no command `%s`\n\n", arg);
        break;
    case USAGE_EXTRA_ARGUMENT:
        written = fprintf(stderr, "error: one argument too many: `%s`\n\n", arg);
        break;
    case USAGE_UNKNOWN_OPTION:
        written = fprintf(stderr, "error: no option `%s`\n\n", arg);
        break;
    case USAGE_MISSING_VALUE:
        written = fprintf(stderr, "error: `%s` names nothing\n\n", arg);
        break;
    case USAGE_REPEATED_OPTION:
        written = fprintf(stderr, "error: `%s` is given twice\n\n", arg);
        break;
    case USAGE_UNKNOWN_TARGET:
        written = fprintf(stderr, "error: no target `%s`\n\n", arg);
        break;
    case USAGE_UNKNOWN_DUMP:
        written = fprintf(stderr, "error: no form `%s`\n\n", arg);
        break;
    case USAGE_NO_HOST:
        (void)fputs("error: this machine is no target: `--target` names one\n", stderr);
        return EXIT_FAILURE;
    case USAGE_OK:
        abort();
    }
    if (written < 0 || fputs(usage, stderr) == EOF || fflush(stderr)) {
        return EXIT_FAILURE;
    }
    return EXIT_USAGE;
}

// Writes what is told so far, before what comes next is written.
static bool flush(Buffer *told) {
    const size_t length = told->length;
    told->length = 0;
    return !length || (fwrite(told->data, 1, length, stderr) == length && !fflush(stderr));
}

static int compile(Program *program, const Command *command, const Request *requests) {
    if (!load_packages(program, requests)) {
        return EXIT_FAILURE;
    }
    Checked checked = {.program = program};
    if (!prepare(&checked)) {
        return EXIT_FAILURE;
    }
    if (!flush(&program->diagnostics)) {
        return EXIT_FAILURE;
    }
    if (command->kind == COMMAND_CHECK) {
        Buffer dump = {.arena = program->arena};
        dump_checked(&checked, command->options.dump, &dump);
        if (dump.length &&
            (fwrite(dump.data, 1, dump.length, stdout) != dump.length || fflush(stdout))) {
            return EXIT_FAILURE;
        }
        return EXIT_SUCCESS;
    }
    if (!checked.entry) {
        const Package *package = program->packages;
        write_path(&program->diagnostics, join(program->arena, package->folder, "src/main.hype"));
        write_string(&program->diagnostics, ": error: ");
        write_string(&program->diagnostics,
                     module_omitted(package, "main") ? LEFT_OUT : "no `fn main`");
        write_string(&program->diagnostics, "\n");
        return EXIT_FAILURE;
    }
    if (command->kind == COMMAND_INTERPRET) {
        return run_program(&checked, command->options.arguments);
    }
    const char *path = command->options.output;
    if (!path) {
        path = destination(program, checked.entry->package);
        if (!path) {
            return EXIT_FAILURE;
        }
    }
    if (path_kind(program->arena, path) == PATH_OTHER) {
        write_path(&program->diagnostics, path);
        write_string(&program->diagnostics, ": error: is no file\n");
        return EXIT_FAILURE;
    }
    Buffer image = {.arena = program->arena};
    if (!executable(&checked, &image)) {
        return EXIT_FAILURE;
    }
    if (!write_file(program->arena, path, (Text){image.data, image.length}, EXECUTABLE_FILE)) {
        const int saved = errno;
        write_path(&program->diagnostics, path);
        write_string(&program->diagnostics, ": error: ");
        system_error(&program->diagnostics, saved);
        write_string(&program->diagnostics, "\n");
        return EXIT_FAILURE;
    }
    return EXIT_SUCCESS;
}

static int run(Arena *arena, const Command *command) {
    Program program = {.arena = arena, .target = command->target, .diagnostics = {.arena = arena}};
    Request *requests = NULL;
    int status = EXIT_FAILURE;
    if (packages_for(&program, command, &requests)) {
        if (command->kind == COMMAND_BUILD) {
            for (const Request *r = requests; r; r = r->next) {
                Arena own = {.exhausted = arena->exhausted};
                const Request one = {.folder = r->folder};
                Program current = {
                    .arena = &own, .target = command->target, .diagnostics = {.arena = &own}};
                status = compile(&current, command, &one);
                if (!flush(&current.diagnostics)) {
                    status = EXIT_FAILURE;
                }
                arena_clear(&own);
                if (status != EXIT_SUCCESS) {
                    break;
                }
            }
        } else {
            status = compile(&program, command, requests);
        }
    }
    return flush(&program.diagnostics) ? status : EXIT_FAILURE;
}
static int dispatch(Arena *arena, int argc, char **argv) {
    Command command = {0};
    const Usage issue = command_parse(argc, argv, &command);
    if (issue.error != USAGE_OK) {
        return usage_error(issue);
    }
    if (command.kind == COMMAND_HELP) {
        return fputs(usage, stdout) != EOF && !fflush(stdout) ? EXIT_SUCCESS : EXIT_FAILURE;
    }
    command.package = host_path(arena, command.package);
    if (command.kind == COMMAND_BUILD && command.options.output) {
        command.options.output = host_path(arena, command.options.output);
    }
    return run(arena, &command);
}
typedef struct {
    int argc;
    char **argv;
    int status;
} Process;
static void compiler(void *data) {
    Process *process = data;
    process->status = EXIT_FAILURE;
    jmp_buf exhausted;
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        (void)fputs("error: out of memory\n", stderr);
        return;
    }
    const HostArguments args = host_arguments(&arena, process->argc, process->argv);
    if (args.values) {
        process->status = dispatch(&arena, args.count, args.values);
    }
    arena_clear(&arena);
}
int main(int argc, char **argv) {
    Process process = {.argc = argc, .argv = argv};
    host_on_stack(STACK_SIZE, compiler, &process);
    return process.status;
}
