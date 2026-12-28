#include "calls/system.h"
#include "driver/given.h"
#include "driver/prepare.h"
#include <stdlib.h>
#include <string.h>

static int run(Arena *arena, HostArguments args) {
    Program program = {.arena = arena, .diagnostics = {.arena = arena}};
    int first = 1;
    if (first < args.count && !strcmp(args.values[first], "--target")) {
        ++first;
        if (first == args.count || !target_parse(args.values[first], &program.target)) {
            return EXIT_USAGE;
        }
        ++first;
    } else if (!host_target(&program.target)) {
        return EXIT_USAGE;
    }
    if (first < args.count && !strcmp(args.values[first], "--stdin")) {
        ++first;
        if (!take_given(&program)) {
            return flush(&program.diagnostics) ? EXIT_USAGE : EXIT_FAILURE;
        }
    }
    // One check is of the executable too, which is written where `build` writes it.
    bool is_built = false;
    if (first < args.count && !strcmp(args.values[first], "--build")) {
        ++first;
        is_built = true;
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
    Stages stages = stages_start();
    int status = EXIT_FAILURE;
    if (packages_for(&program, folder, ONE_PROGRAM, &requests) &&
        prepare_entry(&checked, requests, &stages)) {
        const char *path = is_built ? destination(&program, checked.entry->package) : NULL;
        if (!is_built || (path && write_program(&checked, path, &stages))) {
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
