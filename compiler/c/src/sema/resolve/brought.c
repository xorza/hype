#include "brought.h"
#include "base/arena.h"
#include "manifest/manifest.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

NamedPackages packages_named(const Module *from) {
    const Package *own = from->scope->package;
    Program *program = from->scope->checked->program;
    if (!program->library[LIBRARY_STD] && program->library[LIBRARY_CORE]->role == ROLE_EMBEDDED) {
        program->seeks_std = true;
    }
    size_t capacity = LIBRARY_COUNT;
    for (const Import *edge = own->imports; edge; edge = edge->next) {
        ++capacity;
    }
    NamedPackage *all = NEW(program->arena, NamedPackage, capacity);
    size_t count = 0;
    all[count++] = (NamedPackage){.package = own};
    for (Library which = LIBRARY_CORE; which < LIBRARY_COUNT; ++which) {
        const char *label = library_label(which);
        const Package *library =
            library_seen(program, own, (Text){.data = label, .length = strlen(label)});
        if (library) {
            all[count++] = (NamedPackage){.package = library, .label = label};
        }
    }
    for (const Import *edge = own->imports; edge; edge = edge->next) {
        // A manifest may name one package twice.
        size_t i = 0;
        while (i < count && all[i].package != edge->package) {
            ++i;
        }
        if (i == count) {
            all[count++] =
                (NamedPackage){.package = edge->package, .label = edge->dependency->name};
        }
    }
    return (NamedPackages){.all = all, .count = count};
}

void add_brought(Arena *arena, Brought *found, NamedPackage of, const Module *module,
                 const char *item) {
    if (found->count == BROUGHT_MAX) {
        return;
    }
    Buffer path = {.arena = arena};
    if (of.label) {
        write_string(&path, of.label);
        write_string(&path, ".");
    }
    const size_t start = path.length;
    write_string(&path, module->name);
    for (size_t i = start; i < path.length; ++i) {
        if (path.data[i] == '/') {
            path.data[i] = '.';
        }
    }
    if (item) {
        write_string(&path, ".");
        write_string(&path, item);
    }
    repeat(&path, 0, 1);
    found->paths[found->count++] = path.data;
}

void diagnose_brought(Syntax *s, Span at, const char *text, const Brought *found) {
    assert(found->count <= BROUGHT_MAX);
    Problem problem = {.span = at, .text = text};
    if (found->count) {
        Buffer remark = {.arena = s->arena};
        for (size_t i = 0; i < found->count; ++i) {
            write_string(&remark, !i ? "`use " : i + 1 < found->count ? ", `use " : " or `use ");
            write_string(&remark, found->paths[i]);
            write_string(&remark, "`");
        }
        write_string(&remark, " brings it");
        repeat(&remark, 0, 1);
        problem = with_note(s->arena, problem, (Note){.text = remark.data});
    }
    diagnose(s, problem);
}

void not_declared(Module *here, const Token *at) {
    Syntax *s = here->syntax;
    const char *name = token_text(s, at);
    const bool before_dot = at[1].kind == T_DOT;
    const NamedPackages packages = packages_named(here);
    Brought found = {0};
    for (size_t i = 0; i < packages.count; ++i) {
        const NamedPackage of = packages.all[i];
        for (const Module *m = of.package->modules; m; m = m->next) {
            if (m == here) {
                continue;
            }
            const char *last = strrchr(m->name, '/');
            if (before_dot && !strcmp(last ? last + 1 : m->name, name)) {
                add_brought(s->arena, &found, of, m, NULL);
            }
            const Item *item = item_named(m, name);
            if (item && item->module == m && item->node && item->node->kind != N_FILE &&
                visible_from(here, m, item->node)) {
                add_brought(s->arena, &found, of, m, name);
            }
        }
    }
    diagnose_brought(s, at->span, COMBINE(s->arena, "`", name, "` is not declared"), &found);
}
