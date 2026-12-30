#include "prepare.h"
#include "codegen/image.h"
#include "sema/drive/reach.h"
#include "sema/mir/mir.h"
#include "sema/types/frame.h"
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
bool prepare(Checked *checked, const Request *requests, Metrics *metrics) {
    Program *program = checked->program;
    stage_begin(metrics, STAGE_LOAD);
    if (!load_packages(program, requests)) {
        return false;
    }
    stage_begin(metrics, STAGE_DECLARE);
    if (!check_declarations(checked)) {
        report_errors(program);
        return false;
    }
    stage_begin(metrics, STAGE_CHECK);
    check_program(checked);
    lower(checked, checked->functions);
    reach_program(checked);
    for (Function *f = checked->functions; f; f = f->next) {
        finalize_mir(checked, f, program->arena);
    }
    lay_out_frames(checked);
    check_effect_grants(program);
    metrics_checked(metrics, checked);
    return !report_errors(program) && told(checked) && flush(&program->diagnostics);
}

bool prepare_entry(Checked *checked, const Request *requests, Metrics *metrics) {
    if (!prepare(checked, requests, metrics)) {
        return false;
    }
    if (!checked->entry) {
        Program *program = checked->program;
        write_path(&program->diagnostics,
                   join(program->arena, program->packages->folder, "src/main.hype"));
        write_string(&program->diagnostics, ": error: no `fn main`\n");
        return false;
    }
    lower_runs(checked);
    return true;
}

bool write_program(Checked *checked, const char *path, Metrics *metrics) {
    Program *program = checked->program;
    if (!file_name(path).length) {
        write_path(&program->diagnostics, path);
        write_string(&program->diagnostics, ": error: not a valid path\n");
        return false;
    }
    ++metrics->files.looked_up;
    if (path_kind(program->arena, path) == PATH_OTHER) {
        write_path(&program->diagnostics, path);
        write_string(&program->diagnostics, ": error: is no file\n");
        return false;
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
        write_path(&program->diagnostics, error.path);
        write_string(&program->diagnostics, ": error: ");
        io_reason(&program->diagnostics, error.number);
        write_string(&program->diagnostics, "\n");
        return false;
    }
    return true;
}
