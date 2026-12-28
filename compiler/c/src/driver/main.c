#include "codegen/image.h"
#include "command.h"
#include "given.h"
#include "prepare.h"
#include "sema/mir/mir.h"
#include <stdlib.h>

static bool write_program(Checked *checked, const char *path) {
    Program *program = checked->program;
    if (!file_name(path).length) {
        write_path(&program->diagnostics, path);
        write_string(&program->diagnostics, ": error: not a valid path\n");
        return false;
    }
    if (path_kind(program->arena, path) == PATH_OTHER) {
        write_path(&program->diagnostics, path);
        write_string(&program->diagnostics, ": error: is no file\n");
        return false;
    }
    Buffer image = {.arena = program->arena};
    if (!executable(checked, &image)) {
        return false;
    }
    const WriteError error = write_file(
        program->arena, path, (Text){.data = image.data, .length = image.length}, EXECUTABLE_FILE);
    if (error.path) {
        write_path(&program->diagnostics, error.path);
        write_string(&program->diagnostics, ": error: ");
        io_reason(&program->diagnostics, error.number);
        write_string(&program->diagnostics, "\n");
        return false;
    }
    return true;
}

static bool build(Arena *arena, Target target, const Request *requests, const char *output) {
    for (const Request *r = requests; r; r = r->next) {
        Arena own = {.exhausted = arena->exhausted};
        Program program = {.arena = &own, .target = target, .diagnostics = {.arena = &own}};
        Checked checked = {.program = &program};
        const Request one = {.folder = r->folder};
        bool ok = prepare_entry(&checked, &one);
        if (ok) {
            const char *path = output ? output : destination(&program, checked.entry->package);
            ok = path && write_program(&checked, path);
        }
        ok = flush(&program.diagnostics) && ok;
        arena_clear(&own);
        if (!ok) {
            return false;
        }
    }
    return true;
}
static bool check_sources(Program *program, const Request *requests, Dump form) {
    Checked checked = {.program = program, .discard_mir = form != DUMP_MIR};
    if (!prepare(&checked, requests)) {
        return false;
    }
    Buffer dump = {.arena = program->arena};
    switch (form) {
    case DUMP_HIR:
        dump_hir(&checked, &dump);
        break;
    case DUMP_MIR:
        dump_mir(&checked, &dump);
        break;
    case DUMP_NONE:
        return true;
    }
    return host_write(host_stream(STANDARD_OUTPUT),
                      (Text){.data = dump.data, .length = dump.length});
}
static int compile(Arena *arena, HostArguments args) {
    Command command = {0};
    Buffer out = {.arena = arena};
    const CommandRead result = command_parse(args.count, args.values, &command, &out);
    if (result == PRINT_ANSWER) {
        return host_write(host_stream(STANDARD_OUTPUT),
                          (Text){.data = out.data, .length = out.length})
                   ? EXIT_SUCCESS
                   : EXIT_FAILURE;
    }
    if (result != START_COMMAND) {
        return flush(&out) && result == BAD_USAGE ? EXIT_USAGE : EXIT_FAILURE;
    }

    Program program = {.arena = arena, .target = command.target, .diagnostics = {.arena = arena}};
    const char *path = host_path(arena, command.package);
    const char *output = command.kind == COMMAND_BUILD && command.options.output
                             ? host_path(arena, command.options.output)
                             : NULL;
    const Selection selection = command.kind == COMMAND_CHECK ? ALL_PACKAGES
                                : output                      ? ONE_PROGRAM
                                                              : ALL_PROGRAMS;
    Request *requests = NULL;
    const bool is_given = command.kind == COMMAND_CHECK && command.options.check.is_given;
    bool ok = !is_given || take_given(&program);
    ok = ok && packages_for(&program, path, selection, &requests);
    if (ok) {
        ok = command.kind == COMMAND_CHECK
                 ? check_sources(&program, requests, command.options.check.dump)
                 : build(arena, command.target, requests, output);
    }
    return flush(&program.diagnostics) && ok ? EXIT_SUCCESS : EXIT_FAILURE;
}
int main(int argc, char **argv) {
    return drive(argc, argv, compile);
}
