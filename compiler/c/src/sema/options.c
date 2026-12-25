#include "scope.h"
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
                          .count = count};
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
    *module = (Module){.name = "options", .root = root, .syntax = *s, .next = p->modules};
    return module;
}

void declare_options(Program *program) {
    for (Package *p = program->packages; p; p = p->next) {
        if (!p->manifest.options) {
            continue;
        }
        for (Module *m = p->modules; m; m = m->next) {
            if (!strcmp(m->name, "options")) {
                diagnose(&m->syntax,
                         (Problem){.place = AT_FILE,
                                   .text = "the module `options` is the options that "
                                           "`package.hype` declares, so no file is it too"});
            }
        }
        p->modules = options_module(p);
    }
}

static void set_option(Syntax *s, Package *p, const Entry *option) {
    const Span span = option->value->first->span;
    if (!entry_find(p->manifest.options, option->name)) {
        const char *prefix = combine(s->arena, "`", p->manifest.name, "` has no option `");
        diagnose(s, (Problem){.span = span, .text = combine(s->arena, prefix, option->name, "`")});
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
            diagnose(s, (Problem){.span = span,
                                  .text = combine(s->arena, "the option `", option->name,
                                                  "` is set twice"),
                                  .note_file = &first->syntax->file,
                                  .note_span = first->field->first->span,
                                  .note = "the first is here"});
        }
        return;
    }
    OptionSetting *setting = NEW(s->arena, OptionSetting, 1);
    *setting = (OptionSetting){.syntax = s, .field = option->value};
    value->setting = setting;
}

static bool built_workspace(const Program *program, const Workspace *workspace) {
    for (const Package *p = program->packages; p; p = p->next) {
        if (p->workspace == workspace && p->built) {
            return true;
        }
    }
    return false;
}

void set_options(Program *program) {
    for (Package *p = program->packages; p; p = p->next) {
        Syntax *s = p->manifest.options ? &p->modules->syntax : &p->manifest.syntax;
        for (const Import *edge = p->imports; edge; edge = edge->next) {
            const Dependency *d = edge->dependency;
            if (d->shared || !d->options) {
                continue;
            }
            if (!p->built) {
                diagnose(
                    s,
                    (Problem){
                        .span = d->options->value->first->span,
                        .text = "the options of a dependency are set by the package that is built, "
                                "or by its workspace: another one takes them as they are"});
                break;
            }
            for (const Entry *e = d->options; e; e = e->next) {
                set_option(s, edge->package, e);
            }
        }
    }
    for (Workspace *w = program->workspaces; w; w = w->next) {
        if (!built_workspace(program, w)) {
            continue;
        }
        for (Package *p = program->packages; p; p = p->next) {
            if (p->workspace != w) {
                continue;
            }
            for (const Import *edge = p->imports; edge; edge = edge->next) {
                if (edge->dependency->shared) {
                    for (const Entry *e = edge->dependency->options; e; e = e->next) {
                        set_option(&w->manifest.syntax, edge->package, e);
                    }
                }
            }
        }
    }
}
