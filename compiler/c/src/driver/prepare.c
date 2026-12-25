#include "prepare.h"
#include "sema/mir.h"

bool prepare(Checked *checked) {
    Program *program = checked->program;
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
