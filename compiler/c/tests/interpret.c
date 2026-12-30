#include "calls/system.h"
#include "driver/files.h"
#include "driver/prepare.h"
#include <stdlib.h>
#include <string.h>

static int run(Arena *arena, HostArguments args) {
    Metrics metrics = metrics_start(arena->memory);
    Program program = {.arena = arena, .diagnostics = {.arena = arena}};
    Files files = {.arena = arena, .counts = &metrics.files};
    Graph graph = {.files = &files, .told = &program.diagnostics};
    const char *proven = NULL;
    bool has_target = host_target(&program.target);
    bool is_given = false;
    // One check is of the executable too, which is written where `build` writes it.
    bool is_built = false;
    int first = 1;
    for (; first < args.count && !strncmp(args.values[first], "--", 2) && args.values[first][2];
         ++first) {
        const char *option = args.values[first];
        if (!strcmp(option, "--stdin")) {
            is_given = true;
            continue;
        }
        if (!strcmp(option, "--build")) {
            is_built = true;
            continue;
        }
        const bool is_target = !strcmp(option, "--target");
        if ((!is_target && strcmp(option, "--proven") != 0) || ++first == args.count) {
            return EXIT_USAGE;
        }
        if (is_target) {
            has_target = target_parse(args.values[first], &program.target);
        } else {
            proven = args.values[first];
        }
    }
    if (!has_target) {
        return EXIT_USAGE;
    }
    if (is_given && !take_given(&files, graph.told)) {
        return flush(&program.diagnostics) ? EXIT_USAGE : EXIT_FAILURE;
    }
    const char *folder = ".";
    if (first < args.count && strcmp(args.values[first], "--") != 0) {
        folder = host_path(arena, args.values[first++]);
    }
    if (first < args.count) {
        if (strcmp(args.values[first], "--") != 0) {
            return EXIT_USAGE;
        }
        ++first;
    }
    Request *requests = NULL;
    Checked checked = {.program = &program};
    int status = EXIT_FAILURE;
    if (packages_for(&graph, folder, ONE_PROGRAM, &requests) &&
        prepare_entry(&checked, &(Asked){.graph = &graph, .requests = requests, .proven = proven},
                      &metrics)) {
        const char *path =
            is_built ? destination(&graph, checked.entry->package, program.target) : NULL;
        if (!is_built || (path && write_program(&checked, path, &metrics))) {
            // The program under test must see even arguments that are not UTF-8.
            const HostArguments rest = {.count = args.count - first, .values = args.values + first};
            status = run_program(&checked, rest);
        }
    }
    return flush(&program.diagnostics) ? status : EXIT_FAILURE;
}
int main(int argc, char **argv) {
    return drive(argc, argv, run);
}
