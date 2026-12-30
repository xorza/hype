#include "scope.h"
#include <assert.h>
#include <string.h>

static void check_package_name(const Program *program, Package *p) {
    Manifest *m = &p->manifest;
    if (library_named(m->name) != LIBRARY_NONE) {
        if (p->library == LIBRARY_NONE) {
            diagnose(&m->syntax,
                     (Problem){.span = m->name_span,
                               .text = "the library has this name, and every package has it "
                                       "already: only a member of the workspace of what is built "
                                       "takes its place"});
        }
        return;
    }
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

typedef struct Taken Taken;
struct Taken {
    Manifest *rules;
    const Package *package;
    Taken *next;
};
typedef struct EffectUse EffectUse;
struct EffectUse {
    const char *name;
    const Module *module;
    Span at;
    EffectUse *next;
};

static Manifest *listing(Package *p) {
    return p->workspace ? &p->workspace->manifest : &p->manifest;
}
static void check_grants(Program *program) {
    Arena *arena = program->arena;
    Package **queue = (Package **)NEW(arena, Package *, program->package_count);
    size_t *seen = NEW(arena, size_t, program->package_count);
    memset(seen, 0, program->package_count * sizeof(*seen));
    for (Package *root = program->packages; root; root = root->next) {
        if (root->role != ROLE_BUILT) {
            continue;
        }
        Manifest *list = listing(root);
        // A file that is wrong states nothing, so nothing is refused by it.
        bool checked = list->state != MANIFEST_READ;
        for (Package *previous = program->packages; previous != root; previous = previous->next) {
            if (previous->role == ROLE_BUILT && listing(previous) == list) {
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
            if (p->role == ROLE_BUILT && listing(p) == list) {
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
                if (listing(p) == list || !name) {
                    continue;
                }
                Taken *taken = NEW(arena, Taken, 1);
                *taken = (Taken){.rules = list, .package = p, .next = program->taken};
                program->taken = taken;
                if (!p->manifest.unsafe_code || entry_find(list->allowed, name)) {
                    continue;
                }
                const char *start = combine(arena, "`", name,
                                            "` may have `unsafe` code, which this file allows only "
                                            "to the packages it lists, as `allow_unsafe: [\"");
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
// Whether the package has `unsafe` code. The word starts such code and stands nowhere else, so this
// holds for every target. What cannot be read of a file may be some.
static bool may_have_unsafe(const Package *p) {
    for (const Module *m = p->modules; m; m = m->next) {
        if (m->syntax->error_count) {
            return true;
        }
        for (size_t i = 0; i < m->syntax->count; ++i) {
            if (m->syntax->tokens[i].kind == T_UNSAFE) {
                return true;
            }
        }
    }
    return false;
}
static void check_unsafe_words(const Program *program) {
    for (Package *p = program->packages; p; p = p->next) {
        const Manifest *m = &p->manifest;
        if (m->state == MANIFEST_READ && m->unsafe_code && !is_brought(p) && !may_have_unsafe(p)) {
            diagnose(&p->manifest.syntax,
                     (Problem){.span = m->unsafe_span,
                               .text = "this package has no `unsafe` code, so nobody need allow "
                                       "it any"});
        }
    }
}
static EffectUse *first_use(const Package *p, const char *name) {
    for (EffectUse *use = p->effect_uses; use; use = use->next) {
        if (!strcmp(use->name, name)) {
            return use;
        }
    }
    return NULL;
}
void note_effect_use(const Function *user, const Item *effect, Span at) {
    const Function *owner = user->enclosing ? user->enclosing : user;
    Package *p = owner->package;
    if (owner->node->kind == N_TEST || effect->module->scope->package == p) {
        return;
    }
    EffectUse *use = first_use(p, effect->name);
    if (!use) {
        use = NEW(p->manifest.syntax.arena, EffectUse, 1);
        *use = (EffectUse){.name = effect->name, .next = p->effect_uses};
        p->effect_uses = use;
    } else if (use->module->index < owner->module->index ||
               (use->module == owner->module && use->at.start <= at.start)) {
        return;
    }
    use->module = owner->module;
    use->at = at;
}
static void check_use(const Taken *taken, const EffectUse *use) {
    Manifest *rules = taken->rules;
    const char *name = taken->package->manifest.name;
    const EffectList *list = effect_list(rules, use->name);
    if (list && entry_find(list->packages, name)) {
        return;
    }
    const Span at = list ? list->at : rules->effects_span;
    Buffer text = {.arena = rules->syntax.arena};
    write_string(&text, "`");
    write_string(&text, name);
    write_string(&text, "` uses `");
    write_string(&text, use->name);
    write_string(&text, "`, which this file allows only to the packages it lists, as `");
    if (!at.end) {
        write_string(&text, "allow_effects: (");
    }
    write_string(&text, use->name);
    write_string(&text, ": [\"");
    write_string(&text, name);
    write_string(&text, at.end ? "\"]`" : "\"])`");
    repeat(&text, 0, 1);
    diagnose(&rules->syntax, (Problem){.span = at,
                                       .place = at.end ? AT_SPAN : AT_FILE,
                                       .text = text.data,
                                       .note = "it is used here",
                                       .note_span = use->at,
                                       .note_file = &use->module->syntax->file});
}
static void unused_grants(const Taken *taken) {
    Manifest *rules = taken->rules;
    const char *name = taken->package->manifest.name;
    for (const EffectList *list = rules->effects; list; list = list->next) {
        const Entry *entry = entry_find(list->packages, name);
        if (!entry || first_use(taken->package, list->name)) {
            continue;
        }
        Arena *arena = rules->syntax.arena;
        const char *start = combine(arena, "`", name, "` does not use `");
        const char *text =
            combine(arena, start, list->name,
                    "`: while it is listed, nothing tells of a version that starts to");
        diagnose(&rules->syntax,
                 (Problem){.span = span_of(entry->value), .text = text, .warning = true});
    }
}
void check_effect_grants(const Program *program) {
    for (const Taken *t = program->taken; t; t = t->next) {
        for (const EffectUse *use = t->package->effect_uses; use; use = use->next) {
            check_use(t, use);
        }
    }
    // An incomplete check cannot establish that no body uses an effect.
    if (program_has_error(program)) {
        return;
    }
    for (const Taken *t = program->taken; t; t = t->next) {
        unused_grants(t);
    }
}
static bool parsed(const Program *program) {
    for (const Workspace *w = program->workspaces; w; w = w->next) {
        if (w->manifest.state == MANIFEST_UNPARSED) {
            return false;
        }
    }
    for (const Package *p = program->packages; p; p = p->next) {
        if (p->manifest.state == MANIFEST_UNPARSED) {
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
static void check_module_name(const Module *m) {
    const Text top = {.data = m->name, .length = strcspn(m->name, "/")};
    if (library_labelled(top) != LIBRARY_NONE) {
        diagnose(m->syntax,
                 (Problem){.place = AT_FILE,
                           .text = "`core` and `std` start a path in the packages that every other "
                                   "one has, so no module of a package's own is named so"});
        return;
    }
    for (const char *name = m->name; *name;) {
        const size_t n = strcspn(name, "/");
        const Text part = {.data = name, .length = n};
        bool valid = n > 0 && keyword(part) == T_IDENT;
        for (size_t i = 0; i < n; i++) {
            const char c = name[i];
            if (c != '_' && !(c >= 'a' && c <= 'z') && !(c >= 'A' && c <= 'Z') &&
                !(i && c >= '0' && c <= '9')) {
                valid = false;
            }
        }
        if (!valid) {
            Arena *arena = m->syntax->arena;
            diagnose(m->syntax,
                     (Problem){.place = AT_FILE,
                               .text = combine(arena, "`", copy_text(arena, part),
                                               "` names no module: a file or a folder under `src` "
                                               "is named as a name is written, and no keyword")});
        }
        name += n;
        if (*name) {
            name++;
        }
    }
}
bool check_packages(Program *program) {
    const bool complete = parsed(program);
    for (const Package *p = program->packages; p; p = p->next) {
        for (const Module *m = p->modules; m; m = m->next) {
            check_module_name(m);
        }
    }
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
    check_unsafe_words(program);
    return complete;
}
