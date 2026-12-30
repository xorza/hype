#include "program.h"

bool program_has_error(const Program *program) {
    for (const Workspace *ws = program->workspaces; ws; ws = ws->next) {
        if (ws->manifest.syntax.error_count) {
            return true;
        }
    }
    for (const Package *p = program->packages; p; p = p->next) {
        if (p->manifest.syntax.error_count) {
            return true;
        }
        for (const Module *m = p->modules; m; m = m->next) {
            if (m->syntax->error_count) {
                return true;
            }
        }
    }
    return false;
}
bool is_brought(const Package *package) {
    return package->role == ROLE_EMBEDDED || package->role == ROLE_PROVEN;
}
