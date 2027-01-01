#include "program.h"
#include "manifest/manifest.h"
#include "source/text.h"

Asset *asset_at(const Package *package, Text path) {
    for (Asset *a = package->assets; a; a = a->next) {
        if (equals(path, a->path)) {
            return a;
        }
    }
    return NULL;
}

bool program_has_error(const Program *program) {
    for (const Workspace *ws = program->workspaces; ws; ws = ws->next) {
        if (ws->manifest.syntax.problems.error_count) {
            return true;
        }
    }
    for (const Package *p = program->packages; p; p = p->next) {
        if (p->manifest.syntax.problems.error_count) {
            return true;
        }
        for (const Module *m = p->modules; m; m = m->next) {
            if (m->syntax->problems.error_count) {
                return true;
            }
        }
    }
    return false;
}
bool is_brought(const Package *package) {
    return package->library != LIBRARY_NONE && package->role != ROLE_BUILT;
}
Package *library_seen(const Program *program, const Package *from, Text label) {
    const Library which = library_labelled(label);
    const bool is_seen = from->library == LIBRARY_NONE || which < from->library;
    return is_seen ? program->library[which] : NULL;
}
