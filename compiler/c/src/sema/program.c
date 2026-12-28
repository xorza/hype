#include "program.h"

bool program_has_error(const Program *program) {
    for (const Workspace *ws = program->workspaces; ws; ws = ws->next) {
        if (!manifest_valid(&ws->manifest)) {
            return true;
        }
    }
    for (const Package *p = program->packages; p; p = p->next) {
        if (!manifest_valid(&p->manifest)) {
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
    return package->embedded || (package->proven && !package->built);
}
