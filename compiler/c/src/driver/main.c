#include "base/arena.h"
#include "command.h"
#include "files.h"
#include "graph.h"
#include "host.h"
#include "metrics.h"
#include "prepare.h"
#include "programs.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "source/text.h"
#include <stdlib.h>

static bool build(Memory *memory, const Command *command, const Request *requests,
                  const char *output, Metrics *metrics) {
    for (const Request *r = requests; r; r = r->next) {
        // Each is a program of its own, so an executable is the same bytes whether its package is
        // built alone or with the others.
        Arena arena = {.memory = memory};
        Program program = {
            .arena = &arena, .target = command->target, .diagnostics = {.arena = &arena}};
        const Files files = {.arena = &arena, .counts = &metrics->files};
        Graph graph = {.files = &files, .told = &program.diagnostics};
        const Request one = {.folder = r->folder};
        Checked checked = {.program = &program};
        bool ok = prepare_entry(&checked, &(Asked){.graph = &graph, .requests = &one}, metrics);
        if (ok) {
            const char *path =
                output ? output : destination(&graph, checked.entry->package, program.target);
            ok = path && write_program(&checked, path, metrics);
        }
        ok = flush(&program.diagnostics) && ok;
        arena_clear(&arena);
        if (!ok) {
            return false;
        }
    }
    return true;
}
static bool print(Buffer *told, Text text) {
    return host_write(host_stream(STANDARD_OUTPUT), text) || path_error(told, "<stdout>", NULL);
}
static bool check_sources(Program *program, const Asked *asked, Dump form, Metrics *metrics) {
    Checked checked = {.program = program, .discard_mir = form != DUMP_MIR};
    if (!prepare(&checked, asked, metrics)) {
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
    return print(&program->diagnostics, (Text){.data = dump.data, .length = dump.length});
}
static int compile(Arena *arena, HostArguments args) {
    Command command = {0};
    Buffer out = {.arena = arena};
    const CommandRead result = command_parse(args.count, args.values, &command, &out);
    if (result == PRINT_ANSWER) {
        Buffer told = {.arena = arena};
        const bool ok = print(&told, (Text){.data = out.data, .length = out.length});
        return flush(&told) && ok ? EXIT_SUCCESS : EXIT_FAILURE;
    }
    if (result != START_COMMAND) {
        return flush(&out) && result == BAD_USAGE ? EXIT_USAGE : EXIT_FAILURE;
    }

    Metrics metrics = metrics_start(arena->memory);
    Program program = {.arena = arena, .target = command.target, .diagnostics = {.arena = arena}};
    Buffer *told = &program.diagnostics;
    Files files = {.arena = arena, .counts = &metrics.files};
    Graph graph = {.files = &files, .told = told};
    const char *path = host_path(arena, command.package);
    const char *output = command.kind == COMMAND_BUILD && command.options.output
                             ? host_path(arena, command.options.output)
                             : NULL;
    const Selection selection = command.kind == COMMAND_CHECK ? ALL_PACKAGES
                                : output                      ? ONE_PROGRAM
                                                              : ALL_PROGRAMS;
    Request *requests = NULL;
    const bool is_given = command.kind == COMMAND_CHECK && command.options.check.is_given;
    bool ok = !is_given || take_given(&files, told);
    ok = ok && packages_for(&graph, path, selection, &requests);
    if (ok) {
        const Asked asked = {.graph = &graph, .requests = requests};
        ok = command.kind == COMMAND_CHECK
                 ? check_sources(&program, &asked, command.options.check.dump, &metrics)
                 : build(arena->memory, &command, requests, output, &metrics);
    }
    if (command.is_measured) {
        metrics_tell(&metrics, told);
    }
    return flush(told) && ok ? EXIT_SUCCESS : EXIT_FAILURE;
}
int main(int argc, char **argv) {
    return drive(argc, argv, compile);
}
