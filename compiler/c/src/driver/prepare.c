#include "prepare.h"
#include "sema/mir.h"

bool prepare(Checked *checked) {
    Program *program = checked->program;
    for (const Workspace *w = program->workspaces; w; w = w->next) {
        if (w->manifest.parse_failed) {
            report_errors(program);
            return false;
        }
    }
    for (Package *p = program->packages; p; p = p->next) {
        bool wrong = p->manifest.parse_failed;
        for (Module *m = p->modules; m; m = m->next) {
            if (m->syntax.error_count) {
                wrong = true;
            }
        }
        if (wrong) {
            report_errors(program);
            return false;
        }
    }
    if (!check(checked)) {
        report_errors(program);
        return false;
    }
    lower(checked, checked->functions);
    specialize(checked);
    for (Function *f = checked->functions; f; f = f->next) {
        finalize_mir(checked, f);
    }
    return !report_errors(program);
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
