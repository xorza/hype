#include "prepare.h"
#include "codegen/image.h"
#include "host.h"
#include "program.h"
#include "sema/types/frame.h"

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
bool prepare(Checked *checked) {
    Program *program = checked->program;
    if (!check(checked)) {
        report_errors(program);
        return false;
    }
    lower(checked, checked->functions);
    specialize(checked);
    for (Function *f = checked->functions; f; f = f->next) {
        finalize_mir(checked, f, program->arena);
    }
    lay_out_frames(checked);
    check_effect_grants(program);
    return !report_errors(program) && told(checked);
}
void dump_checked(const Checked *checked, Dump form, Buffer *out) {
    switch (form) {
    case DUMP_HIR:
        dump_hir(checked, out);
        break;
    case DUMP_MIR:
        dump_mir(checked, out);
        break;
    case DUMP_NONE:
        break;
    }
}

bool write_program(Checked *checked, const char *path) {
    Program *program = checked->program;
    const ArenaMark mark = arena_mark(program->arena);
    const Text name = file_name(path);
    if (!name.length) {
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
    if (!executable(checked, name, &image)) {
        return false;
    }
    const WriteError error =
        write_file(program->arena, path, (Text){image.data, image.length}, EXECUTABLE_FILE);
    if (error.path) {
        write_path(&program->diagnostics, error.path);
        write_string(&program->diagnostics, ": error: ");
        io_reason(&program->diagnostics, error.number);
        write_string(&program->diagnostics, "\n");
        return false;
    }
    arena_rewind(program->arena, mark);
    return true;
}
