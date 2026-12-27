#include "driver/calls/runtime.h"
#include "driver/calls/system.h"
#include "format_run.h"
#include "host.h"
#include "prepare.h"
#include "program.h"
#include "sema/mir/mir.h"
#include "syntax/dump.h"
#include "testing.h"
#include <errno.h>

#include <stdio.h>
#include <stdlib.h>

enum { EXIT_USAGE = 2 };
// For what walks a tree, which calls itself for each of its `HEIGHT_MAX` levels.
enum { STACK_SIZE = 1024 * 1024 * 1024 };

enum { STANDARD_OUTPUT = 1, STANDARD_ERROR = 2 };

// Writes what is told so far, before what comes next is written.
static bool flush(Buffer *told) {
    const size_t length = told->length;
    told->length = 0;
    return host_write(host_stream(STANDARD_ERROR), (Text){told->data, length});
}

static int compile(Program *program, const Command *command, Request *requests) {
    if (!load_packages(program, requests)) {
        return EXIT_FAILURE;
    }
    Checked checked = {.program = program,
                       .discard_mir =
                           command->kind == COMMAND_CHECK && command->options.dump != DUMP_MIR};
    if (!prepare(&checked)) {
        return EXIT_FAILURE;
    }
    if (!flush(&program->diagnostics)) {
        return EXIT_FAILURE;
    }
    if (command->kind == COMMAND_CHECK) {
        Buffer dump = {.arena = program->arena};
        dump_checked(&checked, command->options.dump, &dump);
        return host_write(host_stream(STANDARD_OUTPUT), (Text){dump.data, dump.length})
                   ? EXIT_SUCCESS
                   : EXIT_FAILURE;
    }
    if (program->mode != SHIPPED) {
        return run_tests(&checked, requests, command);
    }
    if (!checked.entry) {
        const Package *package = program->packages;
        write_path(&program->diagnostics, join(program->arena, package->folder, "src/main.hype"));
        write_string(&program->diagnostics, ": error: ");
        write_string(&program->diagnostics, "no `fn main`");
        write_string(&program->diagnostics, "\n");
        return EXIT_FAILURE;
    }
    lower_runs(&checked);
    if (command->kind == COMMAND_INTERPRET) {
        return run_program(&checked, command->options.arguments);
    }
    const char *path = command->kind == COMMAND_BUILD ? command->options.output : NULL;
    if (!path) {
        path = destination(program, checked.entry->package);
        if (!path) {
            return EXIT_FAILURE;
        }
    }
    if (!write_program(&checked, path)) {
        return EXIT_FAILURE;
    }
    if (command->kind != COMMAND_RUN) {
        return EXIT_SUCCESS;
    }
    const ProgramArguments args = command->options.arguments;
    const char **arguments = (const char **)NEW(program->arena, const char *, (size_t)args.count);
    for (int i = 0; i < args.count; ++i) {
        arguments[i] = args.values[i];
    }
    const HostCommand start = {.program = path, .count = (size_t)args.count, .args = arguments};
    Ended end = {0};
    if (!host_run(program->arena, start, &end)) {
        const int saved = errno;
        write_path(&program->diagnostics, path);
        write_string(&program->diagnostics, ": error: ");
        io_reason(&program->diagnostics, saved);
        write_string(&program->diagnostics, "\n");
        return EXIT_FAILURE;
    }
    if (!end.killed && end.code <= UINT8_MAX) {
        return (int)end.code;
    }
    write_string(&program->diagnostics, "error: the program was ended: ");
    write_end(&program->diagnostics, end);
    write_string(&program->diagnostics, "\n");
    return EXIT_FAILURE;
}

static int syntax(Arena *arena, const Command *command) {
    const ProgramArguments files = command->options.syntax.files;
    const Grammar grammar = command->options.syntax.manifest ? MANIFEST : MODULE;
    for (int i = 0; i < files.count; ++i) {
        const ArenaMark mark = arena_mark(arena);
        const char *path = host_path(arena, files.values[i]);
        Program program = {.arena = arena, .diagnostics = {.arena = arena}};
        Syntax parsed = {0};
        if (!read_source(&program, path, &parsed)) {
            (void)flush(&program.diagnostics);
            return EXIT_FAILURE;
        }
        Buffer out = {.arena = arena};
        describe(&parsed, grammar, &out);
        if (!host_write(host_stream(STANDARD_OUTPUT), (Text){out.data, out.length})) {
            return EXIT_FAILURE;
        }
        arena_rewind(arena, mark);
    }
    return EXIT_SUCCESS;
}

static int run(Arena *arena, const Command *command) {
    Program program = {.arena = arena, .target = command->target, .diagnostics = {.arena = arena}};
    if (command->kind == COMMAND_TEST) {
        program.mode = TESTED;
    } else if (command->kind == COMMAND_BENCH) {
        program.mode = BENCHED;
    }
    Selection selection = {0};
    int status = EXIT_FAILURE;
    if (command->kind == COMMAND_FMT && command->options.format == FORMAT_STDIN) {
        status = format_input(&program);
    } else if (packages_for(&program, command, &selection)) {
        Request *requests = selection.requests;
        if (command->kind == COMMAND_FMT) {
            status = format_packages(&program, &selection, command->options.format);
        } else if (command->kind == COMMAND_BUILD) {
            for (const Request *r = requests; r; r = r->next) {
                Arena own = {.exhausted = arena->exhausted};
                Request one = {.folder = r->folder};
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
    Buffer out = {.arena = arena};
    const CommandRead result = command_parse(argc, argv, &command, &out);
    if (result == PRINT_ANSWER) {
        return host_write(host_stream(STANDARD_OUTPUT), (Text){out.data, out.length})
                   ? EXIT_SUCCESS
                   : EXIT_FAILURE;
    }
    if (result != START_COMMAND) {
        return flush(&out) && result == BAD_USAGE ? EXIT_USAGE : EXIT_FAILURE;
    }
    if (command.kind == COMMAND_SYNTAX) {
        return syntax(arena, &command);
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
