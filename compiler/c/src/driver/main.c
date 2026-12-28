#include "command.h"
#include "given.h"
#include "prepare.h"
#include "sema/mir/mir.h"
#include <stdlib.h>

static bool build(Arena *arena, const Command *command, const Request *requests, const char *output,
                  Metrics *metrics) {
    for (const Request *r = requests; r; r = r->next) {
        Arena own = {.memory = arena->memory};
        Program program = {.arena = &own,
                           .files = &metrics->files,
                           .target = command->target,
                           .proven = command->proven,
                           .diagnostics = {.arena = &own}};
        Checked checked = {.program = &program};
        const Request one = {.folder = r->folder};
        bool ok = prepare_entry(&checked, &one, metrics);
        if (ok) {
            const char *path = output ? output : destination(&program, checked.entry->package);
            ok = path && write_program(&checked, path, metrics);
        }
        ok = flush(&program.diagnostics) && ok;
        arena_clear(&own);
        if (!ok) {
            return false;
        }
    }
    return true;
}
static bool check_sources(Program *program, const Request *requests, Dump form, Metrics *metrics) {
    Checked checked = {.program = program, .discard_mir = form != DUMP_MIR};
    if (!prepare(&checked, requests, metrics)) {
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

    Metrics metrics = metrics_start(arena->memory);
    Program program = {.arena = arena,
                       .files = &metrics.files,
                       .target = command.target,
                       .proven = command.proven,
                       .diagnostics = {.arena = arena}};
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
                 ? check_sources(&program, requests, command.options.check.dump, &metrics)
                 : build(arena, &command, requests, output, &metrics);
    }
    if (command.is_measured) {
        metrics_tell(&metrics, &program.diagnostics);
    }
    return flush(&program.diagnostics) && ok ? EXIT_SUCCESS : EXIT_FAILURE;
}
int main(int argc, char **argv) {
    return drive(argc, argv, compile);
}
