#include "scope.h"
#include <assert.h>
#include <string.h>

static void check_package_name(const Program *program, Package *p) {
    Manifest *m = &p->manifest;
    for (const Package *first = program->packages; first != p; first = first->next) {
        if (first->manifest.name && !strcmp(m->name, first->manifest.name)) {
            diagnose(&m->syntax,
                     (Problem){.span = m->name_span,
                               .text = combine(program->arena,
                                               "another package of this build has the name `",
                                               m->name, "`"),
                               .note_file = &first->manifest.syntax.file,
                               .note_span = first->manifest.name_span,
                               .note = "the first is here"});
            break;
        }
    }
}
static void check_module_names(const Program *program, Package *p) {
    Manifest *m = &p->manifest;
    for (const Dependency *d = m->dependencies; d; d = d->next) {
        const size_t length = strlen(d->name);
        for (const Module *module = p->modules; module; module = module->next) {
            const char *path = module->name;
            if (!strncmp(path, d->name, length) && (!path[length] || path[length] == '/')) {
                const char *start = combine(program->arena, "the dependency `", d->name,
                                            "` has the name the module in `");
                diagnose(&m->syntax,
                         (Problem){.span = d->at,
                                   .text = combine(program->arena, start, module->syntax->file.path,
                                                   "` starts with")});
                break;
            }
        }
    }
}

static Manifest *listing(Package *p) {
    return p->workspace ? &p->workspace->manifest : &p->manifest;
}
static void check_grants(const Program *program) {
    Arena *arena = program->arena;
    Package **queue = (Package **)NEW(arena, Package *, program->package_count);
    size_t *seen = NEW(arena, size_t, program->package_count);
    memset(seen, 0, program->package_count * sizeof(*seen));
    for (Package *root = program->packages; root; root = root->next) {
        if (!root->built) {
            continue;
        }
        Manifest *list = listing(root);
        bool checked = false;
        for (Package *previous = program->packages; previous != root; previous = previous->next) {
            if (previous->built && listing(previous) == list) {
                checked = true;
                break;
            }
        }
        if (checked) {
            continue;
        }
        size_t count = 0;
        const size_t visit = root->index + 1;
        for (Package *p = root; p; p = p->next) {
            if (p->built && listing(p) == list) {
                queue[count++] = p;
                seen[p->index] = visit;
            }
        }
        // The first shortest dependency path supplies the note. A package enters the queue once.
        for (size_t at = 0; at < count; at++) {
            const Package *from = queue[at];
            for (const Import *edge = from->imports; edge; edge = edge->next) {
                Package *p = edge->package;
                if (seen[p->index] == visit) {
                    continue;
                }
                seen[p->index] = visit;
                assert(count < program->package_count);
                queue[count++] = p;
                const char *name = p->manifest.name;
                if (listing(p) == list || !p->manifest.unsafe_code ||
                    entry_find(list->allowed, name)) {
                    continue;
                }
                const char *start = combine(arena, "`", name,
                                            "` may have `unsafe` code, which this file allows only "
                                            "to the packages it lists, as `allow_unsafe = [\"");
                diagnose(&list->syntax, (Problem){.span = list->allow_span,
                                                  .place = list->allow_span.end ? AT_SPAN : AT_FILE,
                                                  .text = combine(arena, start, name, "\"]`"),
                                                  .note_file = &from->manifest.syntax.file,
                                                  .note_span = edge->dependency->at,
                                                  .note = "it is taken here"});
            }
        }
    }
}
static bool parsed(const Program *program) {
    for (const Workspace *w = program->workspaces; w; w = w->next) {
        if (w->manifest.parse_failed) {
            return false;
        }
    }
    for (const Package *p = program->packages; p; p = p->next) {
        if (p->manifest.parse_failed) {
            return false;
        }
        for (const Module *m = p->modules; m; m = m->next) {
            if (m->syntax->error_count) {
                return false;
            }
        }
    }
    return true;
}
bool check_packages(Program *program) {
    const bool complete = parsed(program);
    declare_options(program);
    for (Package *p = program->packages; p; p = p->next) {
        if (p->manifest.name) {
            check_package_name(program, p);
            if (complete) {
                check_module_names(program, p);
            }
        }
    }
    check_grants(program);
    return complete;
}
