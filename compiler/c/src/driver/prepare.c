#include "prepare.h"
#include "base/arena.h"
#include "codegen/image.h"
#include "files.h"
#include "graph.h"
#include "host.h"
#include "metrics.h"
#include "program.h"
#include "sema/drive/check.h"
#include "sema/mir/run.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "source/text.h"
#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>

// For what walks a tree, which calls itself for each of its `HEIGHT_MAX` levels.
enum { STACK_SIZE = 1024 * 1024 * 1024 };

// Writes what is told so far, before what comes next is written.
bool flush(Buffer *told) {
    const size_t length = told->length;
    told->length = 0;
    return host_write(host_stream(STANDARD_ERROR), (Text){.data = told->data, .length = length});
}

typedef struct {
    int argc;
    char **argv;
    Action action;
    int status;
} Process;
static void apply(void *data) {
    Process *process = data;
    process->status = EXIT_FAILURE;
    Memory memory = {0};
    Arena arena = {.memory = &memory};
    if (setjmp(memory.exhausted)) {
        (void)fputs("error: out of memory\n", stderr);
        return;
    }
    const HostArguments args = host_arguments(&arena, process->argc, process->argv);
    if (args.values) {
        process->status = process->action(&arena, args);
    }
    arena_clear(&arena);
}
int drive(int argc, char **argv, Action action) {
    Process process = {.argc = argc, .argv = argv, .action = action};
    host_on_stack(STACK_SIZE, apply, &process);
    return process.status;
}

// A function that no code is made of has an error that was told, or the compiler has one.
static bool told(const Checked *checked) {
    for (const Function *f = checked->functions; f; f = f->next) {
        if (f->invalid) {
            Buffer *out = &checked->program->diagnostics;
            write_string(out, "error: the compiler found `");
            write_string(out, f->name);
            write_string(out,
                         "` wrong and tells of nothing wrong in it: this is an error of its own\n");
            return false;
        }
    }
    return true;
}
static bool read_and_check(Checked *checked, const Asked *asked, Metrics *metrics) {
    Program *program = checked->program;
    stage_begin(metrics, STAGE_LOAD);
    if (!load_packages(program, asked->graph, asked->requests)) {
        return false;
    }
    stage_begin(metrics, STAGE_DECLARE);
    if (!check_declarations(checked)) {
        report_errors(program);
        return false;
    }
    stage_begin(metrics, STAGE_CHECK);
    check_all(checked);
    metrics_checked(metrics, checked);
    return !report_errors(program) && told(checked);
}
bool prepare(Checked *checked, const Asked *asked, Metrics *metrics) {
    Program *program = checked->program;
    const size_t told_before = program->diagnostics.length;
    bool ok = read_and_check(checked, asked, metrics);
    if (program->seeks_std) {
        // The program is wrong, and is read again with `std`, for what is told to name what that
        // has.
        const Graph graph = *asked->graph;
        Graph again = {.files = graph.files, .told = graph.told};
        program->diagnostics.length = told_before;
        *program = (Program){.arena = program->arena,
                             .target = program->target,
                             .diagnostics = program->diagnostics,
                             .reads_std = true};
        *checked = (Checked){.program = program, .discard_mir = checked->discard_mir};
        ok = read_and_check(checked, &(Asked){.graph = &again, .requests = asked->requests},
                            metrics);
        assert(!ok);
    }
    return ok && flush(&program->diagnostics);
}

bool prepare_entry(Checked *checked, const Asked *asked, Metrics *metrics) {
    if (!prepare(checked, asked, metrics)) {
        return false;
    }
    if (!checked->entry) {
        Program *program = checked->program;
        const char *folder = program->packages->folder.shown;
        return path_error(&program->diagnostics, join(program->arena, folder, "src/main.hype"),
                          "no `fn main`");
    }
    lower_runs(checked);
    return true;
}

bool write_program(Checked *checked, const char *path, Metrics *metrics) {
    Program *program = checked->program;
    if (!file_name(path).length) {
        return path_error(&program->diagnostics, path, "not a valid path");
    }
    ++metrics->files.looked_up;
    if (path_kind(program->arena, path) == PATH_OTHER) {
        return path_error(&program->diagnostics, path, "is no file");
    }
    Buffer image = {.arena = program->arena};
    stage_begin(metrics, STAGE_ENCODE);
    if (!executable(checked, &image)) {
        return false;
    }
    stage_begin(metrics, STAGE_WRITE);
    const WriteError error =
        write_file(program->arena, path, (Text){.data = image.data, .length = image.length},
                   EXECUTABLE_FILE, &metrics->files);
    if (error.path) {
        errno = error.number;
        return path_error(&program->diagnostics, error.path, NULL);
    }
    return true;
}
