#include "scope.h"
#include <stdlib.h>
#include <string.h>

static const char *text(Syntax *s, const Token *t) {
    return copy_text(s->arena, spelling(s, t));
}

static void named(Syntax *s, const Token *at, const char *name, const char *reason) {
    diagnose(s, (Problem){.span = at->span, .text = combine(s->arena, "`", name, reason)});
}
void redeclared(Syntax *s, const Token *at, const char *name, const Token *previous) {
    diagnose(s, (Problem){.span = at->span,
                          .text = combine(s->arena, "`", name, "` is already declared"),
                          .note_file = &s->file,
                          .note_span = previous->span,
                          .note = "declared here"});
}
void check_name(Syntax *s, const Token *at, const char *name) {
    static const char *const builtin[] = {"Str",  "Array", "Self", "Option", "Result",
                                          "Some", "None",  "Ok",   "Err",    "Fmt"};
    bool reserved = primitive(name).kind != UNKNOWN;
    for (size_t i = 0; i < sizeof builtin / sizeof *builtin; i++) {
        if (!strcmp(builtin[i], name)) {
            reserved = true;
            break;
        }
    }
    if (reserved) {
        named(s, at, name, "` is the language's name, and a program cannot declare it");
    }
}
static Item *slot(const Scope *scope, const char *name) {
    size_t hash = 0;
    for (const char *s = name; *s; s++) {
        hash = hash * 31U + (unsigned char)*s;
    }
    size_t i = hash % scope->capacity;
    for (size_t probes = 0; probes < scope->capacity; probes++) {
        Item *item = &scope->slots[i];
        if (!item->name || !strcmp(item->name, name)) {
            return item;
        }
        i = i + 1 == scope->capacity ? 0 : i + 1;
    }
    abort();
}
const Item *item_named(const Module *module, const char *name) {
    if (!module->scope) {
        return NULL;
    }
    const Item *item = slot(module->scope, name);
    return item->name ? item : NULL;
}
static Item *insert(Module *m, const Token *at) {
    Syntax *s = &m->syntax;
    const char *name = text(s, at);
    check_name(s, at, name);
    Item *item = slot(m->scope, name);
    if (item->name) {
        redeclared(s, at, name, item->at);
        return NULL;
    }
    *item = (Item){.name = name, .at = at, .module = m};
    return item;
}
static const char *last_part(const char *name) {
    const char *last = strrchr(name, '/');
    return last ? last + 1 : name;
}
static Module *module_at(Package *p, const char *name) {
    for (Module *m = p->modules; m; m = m->next) {
        if (!strcmp(m->name, name)) {
            return m;
        }
    }
    return NULL;
}
void check_visibility(Module *from, const Token *at, const Module *owner, const Node *item,
                      const Token *declared) {
    const Tag visible = tag_of(item, R_VISIBILITY);
    if (from == owner || visible == V_EXPORTED) {
        return;
    }
    const bool own = owner->scope && owner->scope->package == from->scope->package;
    const char *reason = "` is private to its module";
    if (visible == V_PACKAGE) {
        if (own) {
            return;
        }
        reason = "` is private to its package";
    } else if (visible == V_PARENT) {
        const char *name = owner->name;
        const char *last = strrchr(name, '/');
        if (own && last) {
            const size_t len = (size_t)(last - name);
            if (!strncmp(name, from->name, len) && (!from->name[len] || from->name[len] == '/')) {
                return;
            }
        }
        reason = "` is private to its parent";
    }
    Syntax *s = &from->syntax;
    diagnose(s, (Problem){.span = at->span,
                          .text = combine(s->arena, "`", text(s, at), reason),
                          .note_file = &owner->syntax.file,
                          .note_span = declared->span,
                          .note = "declared here"});
}
static const Item *item_of(Module *from, Module *module, const Token *at) {
    Syntax *s = &from->syntax;
    const char *name = text(s, at);
    const Item *item = item_named(module, name);
    if (!item || item->module != module || !item->node || item->node == module->root) {
        named(s, at, name, "` is not declared");
        return NULL;
    }
    check_visibility(from, at, module, item->node, item->at);
    return item;
}
const Item *lookup_item(Module *here, const Node *path) {
    Syntax *s = &here->syntax;
    const char *name = text(s, path->first);
    const Item *item = item_named(here, name);
    if (!item) {
        named(s, path->first, name, "` is not declared");
        return NULL;
    }
    if (path->kind == N_NAME || !item->node) {
        return item;
    }
    if (path->kind == N_FIELD && required(path, R_BASE)->kind == N_NAME &&
        item->node->kind == N_FILE) {
        return item_of(here, item->module, token_of(path, R_NAME));
    }
    diagnose(s, (Problem){.span = span_of(path), .text = "expected a name in a module"});
    return NULL;
}
static void use_path(Program *program, Module *m, const char *full, const Token *at, Span span) {
    Syntax *s = &m->syntax;
    Package *p = m->scope->package;
    const char *slash = strchr(full, '/');
    const char *name = full;
    if (slash) {
        const Text first = {full, (size_t)(slash - full)};
        if (p != program->core && equals(first, "core")) {
            p = program->core;
            name = slash + 1;
        } else {
            for (const Import *edge = p->imports; edge; edge = edge->next) {
                if (equals(first, edge->dependency->name)) {
                    p = edge->package;
                    name = slash + 1;
                    break;
                }
            }
        }
    }
    Module *module = module_at(p, name);
    const Item *target = NULL;
    if (!module) {
        const char *last = last_part(name);
        const char *parent =
            last == name ? "" : copy_text(s->arena, (Text){name, (size_t)(last - name) - 1});
        Module *owner = module_at(p, parent);
        if (owner) {
            target = item_of(m, owner, at);
        } else {
            diagnose(s, (Problem){.span = span, .text = "no module or item is at this path"});
        }
    }
    Item *use = insert(m, at);
    if (!use) {
        return;
    }
    if (module) {
        use->module = module;
        use->node = module->root;
    } else if (target) {
        use->node = target->node;
        use->module = target->module;
        use->value = target->value;
    }
}
static void imports(Program *program, Module *m) {
    Syntax *s = &m->syntax;
    const char *last = last_part(m->name);
    if (last != m->name) {
        const char *path = copy_text(s->arena, (Text){m->name, (size_t)(last - m->name) - 1});
        Module *parent = module_at(m->scope->package, path);
        const Item *other = parent ? item_named(parent, last) : NULL;
        if (other && other->module == parent && other->node) {
            const char *start = combine(s->arena, "`", last, "` is also the module in `");
            diagnose(&parent->syntax,
                     (Problem){.span = other->at->span,
                               .text = combine(s->arena, start, s->file.path, "`")});
        }
    }
    for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
        if (n->kind != N_USE) {
            continue;
        }
        const Node *path = required(n, R_PATH);
        Buffer buffer = {.arena = s->arena};
        for (const Token *t = path->first; t <= path->last; t++) {
            if (t->kind == T_IDENT) {
                if (buffer.length) {
                    repeat(&buffer, '/', 1);
                }
                append(&buffer, spelling(s, t));
            }
        }
        const Node *names = child(n, R_NAMES);
        if (!names) {
            repeat(&buffer, 0, 1);
            use_path(program, m, buffer.data, path->last, span_of(path));
        } else {
            repeat(&buffer, '/', 1);
            const size_t start = buffer.length;
            for (const Node *name = names; name; name = name->next) {
                buffer.length = start;
                append(&buffer, spelling(s, name->first));
                repeat(&buffer, 0, 1);
                use_path(program, m, buffer.data, name->first, span_of(name));
            }
        }
    }
}
static Function **collect(Package *package, Module *m, Checked *checked, Function **tail) {
    Syntax *s = &m->syntax;
    Arena *arena = s->arena;
    size_t names = 0;
    const Node *nodes = child(m->root, R_ITEMS);
    for (const Node *n = nodes; n; n = n->next) {
        names++;
        if (n->kind == N_USE) {
            for (const Node *it = child(n, R_NAMES); it; it = it->next) {
                names++;
            }
        }
    }
    Scope *scope = NEW(arena, Scope, 1);
    m->scope = scope;
    *scope = (Scope){.package = package, .capacity = names * 2 + 1};
    scope->slots = NEW(arena, Item, scope->capacity);
    memset(scope->slots, 0, scope->capacity * sizeof(Item));
    Item **next = &scope->first;
    if (child(m->root, R_WHEN)) {
        diagnose(s, (Problem){.span = span_of(m->root),
                              .text = "the C bootstrap does not check this yet"});
    }
    for (const Node *n = nodes; n; n = n->next) {
        if (n->kind == N_USE) {
            continue;
        }
        if (n->kind != N_FN && n->kind != N_STRUCT) {
            diagnose(s, (Problem){.span = span_of(n),
                                  .text = "the C bootstrap does not check this yet"});
            continue;
        }
        Item *item = insert(m, token_of(n, R_NAME));
        if (!item) {
            continue;
        }
        item->node = n;
        *next = item;
        next = &item->next;
        if (n->kind == N_FN) {
            Function *fn = NEW(arena, Function, 1);
            *fn = (Function){.name = item->name,
                             .package = package,
                             .module = m,
                             .node = n,
                             .index = checked->count++};
            item->value.function = fn;
            *tail = fn;
            tail = &fn->next;
        } else {
            Record *record = NEW(arena, Record, 1);
            *record = (Record){.item = item};
            item->value.record = record;
        }
    }
    return tail;
}
void resolve(Checked *checked) {
    Program *program = checked->program;
    Function **tail = &checked->functions;
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            tail = collect(p, m, checked, tail);
        }
    }
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            imports(program, m);
        }
        Module *main_module = module_at(p, "main");
        const Item *entry = main_module ? item_named(main_module, "main") : NULL;
        if (p->manifest.executable &&
            (!entry || entry->module != main_module || !entry->node || entry->node->kind != N_FN ||
             tag_of(entry->node, R_LINKAGE) == V_EXTERN)) {
            diagnose(&p->manifest.syntax,
                     (Problem){.span = p->manifest.executable_span,
                               .text = "this names the executable of a program, and the package "
                                       "has no `fn main`"});
        }
    }
}
