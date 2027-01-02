#include "packages.h"
#include "base/arena.h"
#include "manifest/manifest.h"
#include "options.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static void check_package_name(const Program *program, Package *p) {
    Manifest *m = &p->manifest;
    if (library_named(m->name) != LIBRARY_NONE) {
        if (p->library == LIBRARY_NONE) {
            diagnose(&m->syntax, (Problem){.span = m->name_span,
                                           .text = "the library has this name: only a member of "
                                                   "the workspace of what is built "
                                                   "takes its place"});
        }
        return;
    }
    for (const Package *first = program->packages; first != p; first = first->next) {
        if (first->manifest.name && !strcmp(m->name, first->manifest.name)) {
            diagnose(
                &m->syntax,
                with_note(m->syntax.arena,
                          (Problem){.span = m->name_span,
                                    .text = COMBINE(program->arena,
                                                    "another package of this build has the name `",
                                                    m->name, "`")},
                          note_at(&first->manifest.syntax, first->manifest.name_span,
                                  "the first is here")));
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
                diagnose(&m->syntax,
                         (Problem){.span = d->at,
                                   .text = COMBINE(program->arena, "the dependency `", d->name,
                                                   "` has the name the module in `",
                                                   module->syntax->file.path, "` starts with")});
                break;
            }
        }
    }
}

typedef struct Taken Taken;
struct Taken {
    Manifest *rules;
    const Package *package;
    // The package that takes it first, and where its manifest names it.
    const Package *by;
    Span at;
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
// Lists what each build takes from outside.
static void find_taken(Program *program) {
    Arena *arena = program->arena;
    Package **queue = (Package **)NEW(arena, Package *, program->package_count);
    size_t *seen = NEW(arena, size_t, program->package_count);
    memset(seen, 0, program->package_count * sizeof(*seen));
    Taken **last = &program->taken;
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
        // By the first shortest path to it. A package enters the queue once.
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
                if (listing(p) == list || !p->manifest.name) {
                    continue;
                }
                Taken *taken = NEW(arena, Taken, 1);
                *taken =
                    (Taken){.rules = list, .package = p, .by = from, .at = edge->dependency->at};
                *last = taken;
                last = &taken->next;
            }
        }
    }
}
// Whether the package has `unsafe` code. The word starts such code and stands nowhere else, and a
// `gpu fn` is some, and so is a file for any target, so this holds for every one. What cannot be
// read of a file may be some.
static bool may_have_unsafe(const Package *p) {
    if (p->manifest.has_files) {
        return true;
    }
    for (const Module *m = p->modules; m; m = m->next) {
        if (m->syntax->problems.error_count) {
            return true;
        }
        for (size_t i = 0; i < m->syntax->count; ++i) {
            if (m->syntax->tokens[i].kind == T_UNSAFE || is_gpu(m->syntax, &m->syntax->tokens[i])) {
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
// Something that a package does and that the file of a build does not allow: it has `unsafe` code,
// or uses an effect, where there is a `use`.
typedef struct {
    const Taken *taken;
    const EffectUse *use;
} Missing;
static const char *used_name(const Missing *missing) {
    return missing->use ? missing->use->name : "";
}
// By the effects and then the packages, `unsafe` code first.
static int by_name(const void *left, const void *right) {
    const Missing *a = left, *b = right;
    const int order = strcmp(used_name(a), used_name(b));
    return order ? order
                 : strcmp(a->taken->package->manifest.name, b->taken->package->manifest.name);
}
// Adds what is missing, once for each name: of two packages that have one, which is an error of its
// own, the first that is reached is told of.
static void add_missing(Missing *all, size_t *count, Missing one) {
    const char *name = one.taken->package->manifest.name;
    for (size_t i = 0; i < *count; ++i) {
        if (!strcmp(all[i].taken->package->manifest.name, name) &&
            !strcmp(used_name(&all[i]), used_name(&one))) {
            return;
        }
    }
    all[(*count)++] = one;
}
// What the file of `rules` does not allow. `count` is how many.
static Missing *missing_grants(const Program *program, const Manifest *rules, size_t *count) {
    size_t capacity = 0;
    for (const Taken *t = program->taken; t; t = t->next) {
        ++capacity;
        for (const EffectUse *use = t->package->effect_uses; use; use = use->next) {
            ++capacity;
        }
    }
    Missing *missing = NEW(program->arena, Missing, capacity);
    *count = 0;
    for (const Taken *t = program->taken; t; t = t->next) {
        const Manifest *m = &t->package->manifest;
        if (t->rules != rules) {
            continue;
        }
        if (m->unsafe_code && !entry_find(rules->allowed, m->name)) {
            add_missing(missing, count, (Missing){.taken = t});
        }
        for (const EffectUse *use = t->package->effect_uses; use; use = use->next) {
            const EffectList *list = effect_list(rules, use->name);
            if (!list || !entry_find(list->packages, m->name)) {
                add_missing(missing, count, (Missing){.taken = t, .use = use});
            }
        }
    }
    qsort(missing, *count, sizeof *missing, by_name);
    return missing;
}
// Writes the packages of `list`, and those of `missing` that need the effect `name`, or `unsafe`
// code where that is empty.
static void write_list(Buffer *out, const Entry *list, const Missing *missing, size_t count,
                       const char *name) {
    const char *before = "[\"";
    for (const Entry *entry = list; entry; entry = entry->next) {
        write_string(out, before);
        write_string(out, entry->name);
        before = "\", \"";
    }
    for (size_t i = 0; i < count; ++i) {
        if (!strcmp(used_name(&missing[i]), name)) {
            write_string(out, before);
            write_string(out, missing[i].taken->package->manifest.name);
            before = "\", \"";
        }
    }
    write_string(out, *before == '[' ? "[],\n" : "\"],\n");
}
static void write_effect(Buffer *out, const Entry *list, const Missing *missing, size_t count,
                         const char *name) {
    write_string(out, TAB);
    write_string(out, name);
    write_string(out, ": ");
    write_list(out, list, missing, count, name);
}
// The fields that allow what `rules` do and the `count` of `missing`, those of the two that miss
// any.
static const char *granting_fields(const Manifest *rules, const Missing *missing, size_t count) {
    Buffer out = {.arena = rules->syntax.arena};
    if (!missing[0].use) {
        write_string(&out, "allow_unsafe: ");
        write_list(&out, rules->allowed, missing, count, "");
    }
    if (missing[count - 1].use) {
        write_string(&out, "allow_effects: (\n");
        for (const EffectList *list = rules->effects; list; list = list->next) {
            write_effect(&out, list->packages, missing, count, list->name);
        }
        const char *last = "";
        for (size_t i = 0; i < count; ++i) {
            const char *name = used_name(&missing[i]);
            if (strcmp(name, last) != 0 && !effect_list(rules, name)) {
                write_effect(&out, NULL, missing, count, name);
            }
            last = name;
        }
        write_string(&out, "),\n");
    }
    repeat(&out, 0, 1);
    return out.data;
}
static void check_grants(const Program *program, Manifest *rules) {
    size_t count = 0;
    const Missing *missing = missing_grants(program, rules, &count);
    if (!count) {
        return;
    }
    Note *notes = NEW(program->arena, Note, count);
    for (size_t i = 0; i < count; ++i) {
        const Taken *taken = missing[i].taken;
        const EffectUse *use = missing[i].use;
        Buffer text = {.arena = program->arena};
        write_string(&text, "`");
        write_string(&text, taken->package->manifest.name);
        if (use) {
            write_string(&text, "` uses `");
            write_string(&text, use->name);
            write_string(&text, "` at ");
            write_position(&text, &use->module->syntax->file, use->at.start);
        } else {
            write_string(&text, "` may have `unsafe` code, and is taken at ");
            write_position(&text, &taken->by->manifest.syntax.file, taken->at.start);
        }
        repeat(&text, 0, 1);
        notes[i] = (Note){.text = text.data};
    }
    diagnose(&rules->syntax,
             (Problem){.place = AT_FILE,
                       .text = "this file does not allow all that its build takes, and does with "
                               "these lines, in the place of any it has of them:",
                       .lines = granting_fields(rules, missing, count),
                       .notes = notes,
                       .note_count = count});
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
        const char *text =
            COMBINE(arena, "`", name, "` does not use `", list->name,
                    "`: while it is listed, nothing tells of a version that starts to");
        diagnose(&rules->syntax,
                 (Problem){.span = span_of(entry->value), .text = text, .warning = true});
    }
}
void check_all_grants(const Program *program) {
    // Those of one file lie together.
    const Taken *before = NULL;
    for (const Taken *t = program->taken; t; t = t->next) {
        if (!before || t->rules != before->rules) {
            check_grants(program, t->rules);
        }
        before = t;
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
            if (m->syntax->problems.error_count) {
                return false;
            }
        }
    }
    return true;
}
static void check_module_name(const Module *m) {
    const Text top = {.data = m->name, .length = strcspn(m->name, "/")};
    if (library_labelled(top) != LIBRARY_NONE) {
        diagnose(m->syntax, (Problem){.place = AT_FILE,
                                      .text = "`core` and `std` start a path in the library, so no "
                                              "module of a package's own is named so"});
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
                               .text = COMBINE(arena, "`", copy_text(arena, part),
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
    find_taken(program);
    check_unsafe_words(program);
    return complete;
}
