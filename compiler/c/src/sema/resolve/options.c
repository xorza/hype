#include "options.h"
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

// A manifest option binds a constant in the package. Keep its syntax in the
// manifest so every use, including a build condition, sees the same item.
static Module *options_module(Package *p) {
    Syntax *s = &p->manifest.syntax;
    Node *root = arena_take(s->arena, 1, sizeof(Node) + sizeof(Field));
    *root = (Node){.kind = N_FILE, .count = 1};
    root->fields[0] = (Field){.kind = LIST, .role = R_ITEMS};
    Node **tail = &root->fields[0].value.node;
    for (const Entry *entry = p->manifest.options; entry; entry = entry->next) {
        const Node *field = entry->value;
        assert(field->kind == N_LABELED);
        const size_t count = field->count + 1;
        Node *binding = arena_take(s->arena, 1, sizeof(Node) + count * sizeof(Field));
        *binding = (Node){.first = field->first,
                          .last = field->last,
                          .kind = N_COMPTIME_LET,
                          .height = field->height,
                          .nested = field->nested,
                          .count = (uint8_t)count};
        binding->fields[0] = (Field){.kind = TAG, .role = R_VISIBILITY, .value.tag = V_EXPORTED};
        memcpy(binding->fields + 1, field->fields, field->count * sizeof(Field));
        *tail = binding;
        tail = &binding->next;
        if (!root->first) {
            root->first = field->first;
        }
        root->last = field->last;
        if (root->height <= field->height) {
            root->height = field->height + 1;
        }
    }
    Module *module = NEW(s->arena, Module, 1);
    *module = (Module){.name = "options", .root = root, .syntax = s, .next = p->modules};
    return module;
}

void declare_options(Program *program) {
    for (Package *p = program->packages; p; p = p->next) {
        if (!p->manifest.options) {
            continue;
        }
        for (Module *m = p->modules; m; m = m->next) {
            if (!strcmp(m->name, "options")) {
                diagnose(m->syntax,
                         (Problem){.place = AT_FILE,
                                   .text = "the module `options` is the options that "
                                           "`package.hon` declares, so no file is it too"});
            }
        }
        p->modules = options_module(p);
    }
}

static void set_option(Syntax *s, Package *p, const Entry *option) {
    if (!p->manifest.name) {
        return;
    }
    const Span span = option->value->first->span;
    if (!entry_find(p->manifest.options, option->name)) {
        diagnose(s, (Problem){.span = span,
                              .text = COMBINE(s->arena, "`", p->manifest.name, "` has no option `",
                                              option->name, "`")});
        return;
    }
    const Item *item = item_named(p->modules, option->name);
    if (!item || item->module != p->modules || item->node->kind != N_COMPTIME_LET) {
        return;
    }
    Constant *value = item->value.constant;
    const OptionSetting *first = value->setting;
    if (first) {
        if (first->field != option->value) {
            diagnose(s, with_note(s->arena,
                                  (Problem){.span = span,
                                            .text = COMBINE(s->arena, "the option `", option->name,
                                                            "` is set twice")},
                                  note_at(first->syntax, first->field->first->span,
                                          "the first is here")));
        }
        return;
    }
    OptionSetting *setting = NEW(s->arena, OptionSetting, 1);
    *setting = (OptionSetting){.syntax = s, .field = option->value};
    value->setting = setting;
}

static void not_built(Syntax *s, const Entry *options) {
    diagnose(s, (Problem){.span = options->value->first->span,
                          .text = "the options of a dependency are set by the package that is "
                                  "built, or by its workspace: another one takes them as they "
                                  "are"});
}

// What `p` sets first of another package, by where it stands.
static const Entry *first_set(const Program *program, const Package *p) {
    const Entry *first = program->library[LIBRARY_STD] ? p->manifest.std_options : NULL;
    for (const Import *edge = p->imports; edge; edge = edge->next) {
        const Dependency *d = edge->dependency;
        if (!d->shared && d->options &&
            (!first || span_of(d->options->value).start < span_of(first->value).start)) {
            first = d->options;
        }
    }
    return first;
}

static bool built_workspace(const Program *program, const Workspace *workspace) {
    for (const Package *p = program->packages; p; p = p->next) {
        if (p->workspace == workspace && p->role == ROLE_BUILT) {
            return true;
        }
    }
    return false;
}

static void set_all(Syntax *s, Package *p, const Entry *options) {
    for (const Entry *e = options; e; e = e->next) {
        set_option(s, p, e);
    }
}

void set_options(Program *program) {
    Package *std = program->library[LIBRARY_STD];
    for (Package *p = program->packages; p; p = p->next) {
        Syntax *s = &p->manifest.syntax;
        if (p->role != ROLE_BUILT) {
            const Entry *first = first_set(program, p);
            if (first) {
                not_built(s, first);
            }
            continue;
        }
        if (std) {
            set_all(s, std, p->manifest.std_options);
        }
        for (const Import *edge = p->imports; edge; edge = edge->next) {
            const Dependency *d = edge->dependency;
            if (!d->shared) {
                set_all(s, edge->package, d->options);
            }
        }
    }
    for (Workspace *w = program->workspaces; w; w = w->next) {
        if (!built_workspace(program, w)) {
            continue;
        }
        if (std) {
            set_all(&w->manifest.syntax, std, w->manifest.std_options);
        }
        for (const Import *edge = w->shared; edge; edge = edge->next) {
            set_all(&w->manifest.syntax, edge->package, edge->dependency->options);
        }
    }
}
