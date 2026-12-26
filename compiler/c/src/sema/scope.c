#include "condition.h"
#include "reflection.h"
#include "traits.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static const char *text(Syntax *s, const Token *t) {
    return copy_text(s->arena, spelling(s, t));
}

static void named(Syntax *s, const Token *at, const char *name, const char *reason) {
    diagnose(s, (Problem){.span = at->span, .text = combine(s->arena, "`", name, reason)});
}
void redeclared_in(Syntax *s, const Token *at, const char *name, const Syntax *other,
                   const Token *previous) {
    diagnose(s, (Problem){.span = at->span,
                          .text = combine(s->arena, "`", name, "` is already declared"),
                          .note_file = &other->file,
                          .note_span = previous->span,
                          .note = "declared here"});
}
void redeclared(Syntax *s, const Token *at, const char *name, const Token *previous) {
    redeclared_in(s, at, name, s, previous);
}
void check_unsafe(Module *module, Span at) {
    if (unsafe_refused(&module->scope->package->manifest)) {
        diagnose(module->syntax, (Problem){.span = at,
                                           .text = "this package does not allow unsafe code: its "
                                                   "manifest has no `unsafe = true`"});
    }
}
bool reserved_name(const char *name) {
    return primitive(name).kind != UNKNOWN || !strcmp(name, "Array") || !strcmp(name, "Self") ||
           implicit_type(name) != LI_NONE ||
           implicit_variant((Text){name, strlen(name)}) != LI_NONE;
}
bool check_name(Syntax *s, const Token *at, const char *name) {
    if (reserved_name(name)) {
        named(s, at, name, "` is the language's name, and a program cannot declare it");
        return false;
    }
    return true;
}
bool reserved_member_name(const char *name) {
    return reserved_name(name) || !strcmp(name, "drop");
}
bool check_member_name(Syntax *s, const Node *n, const char *name) {
    const Token *token = token_of(n, R_NAME);
    if (reserved_member_name(name) ||
        (n->kind == N_COMPTIME_LET && type_property(spelling(s, token)))) {
        named(s, token, name, "` is the language's name, and a program cannot declare it");
        return false;
    }
    return true;
}
size_t name_hash(const char *name) {
    size_t hash = 0;
    for (const char *s = name; *s; s++) {
        hash = hash * 31U + (unsigned char)*s;
    }
    return hash;
}
static Item *slot(const Scope *scope, const char *name) {
    size_t i = name_hash(name) % scope->capacity;
    const size_t start = i;
    while (scope->slots[i].name && strcmp(scope->slots[i].name, name) != 0) {
        i = i + 1 == scope->capacity ? 0 : i + 1;
        if (i == start) {
            abort();
        }
    }
    return &scope->slots[i];
}
const Item *item_named(const Module *module, const char *name) {
    if (!module->scope) {
        return NULL;
    }
    const Item *item = slot(module->scope, name);
    const Item *global = module->scope->lang->items[implicit_type(name)];
    if (global) {
        return global;
    }
    return item->name ? item : NULL;
}
static Item *insert(Module *m, const Token *at, const char *name) {
    Syntax *s = m->syntax;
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
static Text parent(const Module *m) {
    const char *slash = strrchr(m->name, '/');
    return (Text){m->name, slash ? (size_t)(slash - m->name) : 0};
}
static bool within(Text root, const char *name) {
    return !root.length || (!strncmp(root.data, name, root.length) &&
                            (!name[root.length] || name[root.length] == '/'));
}
static const char *privacy(Arena *arena, const Module *owner, Tag visible) {
    if (visible == V_PACKAGE) {
        return "` is private to its package";
    }
    if (visible == V_PARENT) {
        char *name = copy_text(arena, parent(owner));
        for (char *p = name; *p; p++) {
            if (*p == '/') {
                *p = '.';
            }
        }
        return combine(arena, "` is private to `", name, "` and the modules under it");
    }
    return "` is private to its module";
}
static Tag with_item(const Item *item, Tag outer) {
    const Tag visible = tag_of(item->node, R_VISIBILITY);
    return visible < outer ? visible : outer;
}
static Tag exposure_of_type(Type type, Tag outer) {
    if (element_if_any(type)) {
        return exposure_of_type(*element_of(type), outer);
    }
    if (bound_if_any(type)) {
        return exposure_of_args(trait_arguments(object_bound(type)),
                                with_item(object_bound(type)->trait->item, outer));
    }
    if (type.kind == FUNCTION_TYPE) {
        const Function *f = signature_of(type);
        outer = exposure_of_type(f->result, outer);
        for (size_t i = 0; i < f->arity; i++) {
            outer = exposure_of_type(f->params[i].type, outer);
        }
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record_of(type)->count; i++) {
            outer = exposure_of_type(record_of(type)->members[i].type, outer);
        }
    } else if (record_if_any(type) && named_record(type)->item) {
        return exposure_of_args(named_record(type)->generics,
                                with_item(named_record(type)->item, outer));
    }
    return outer;
}
Tag exposure_of_args(Generics args, Tag outer) {
    for (size_t i = 0; i < args.count && outer > V_PRIVATE; i++) {
        outer = exposure_of_type(args.args[i].type, outer);
    }
    return outer;
}
Tag exposure_of_member(const Function *function) {
    return function->effect_owner ? with_item(function->effect_owner->item, V_EXPORTED)
                                  : exposure_of_type(function->owner, V_EXPORTED);
}
Tag exposed_by(Module *module, const Node *item, Tag outer) {
    Tag visible = tag_of(item, R_VISIBILITY);
    if (visible == V_PARENT && !parent(module).length) {
        const Token *keyword = item->first;
        while (keyword < item->last && keyword->kind != T_PUB) {
            keyword++;
        }
        diagnose(module->syntax,
                 (Problem){
                     .span = keyword->span,
                     .text = "no module is above this one, so `pub(parent)` is `pub`: write that"});
        visible = V_PACKAGE;
    }
    return visible < outer ? visible : outer;
}
void check_exposure(Module *from, const Token *at, Tag exposed, const Item *item) {
    const Tag own = tag_of(item->node, R_VISIBILITY);
    if (exposed <= V_PRIVATE || own == V_EXPORTED) {
        return;
    }
    if (own == V_PACKAGE && exposed <= V_PACKAGE) {
        return;
    }
    if (own == V_PARENT && exposed == V_PARENT && within(parent(item->module), parent(from).data)) {
        const Text below = parent(from);
        if (below.length >= parent(item->module).length) {
            return;
        }
    }
    Syntax *s = from->syntax;
    const char *name = exposed == V_EXPORTED  ? "export"
                       : exposed == V_PACKAGE ? "pub"
                                              : "pub(parent)";
    const char *start = combine(s->arena, "`", item->name, privacy(s->arena, item->module, own));
    diagnose(s, (Problem){.span = at->span,
                          .text = combine(s->arena, start, ", and what is `",
                                          combine(s->arena, name, "` names it", "")),
                          .note_file = &item->module->syntax->file,
                          .note_span = token_of(item->node, R_NAME)->span,
                          .note = "declared here"});
}
bool visible_from(const Module *from, const Module *owner, const Node *item) {
    const Tag visible = tag_of(item, R_VISIBILITY);
    if (from == owner || visible == V_EXPORTED) {
        return true;
    }
    const bool own = owner->scope && owner->scope->package == from->scope->package;
    if (own &&
        (visible == V_PACKAGE || (visible == V_PARENT && within(parent(owner), from->name)))) {
        return true;
    }
    return false;
}
bool check_field_visibility(Checker *c, Type type, const Member *field, Span at,
                            FieldAccess access) {
    const Module *owner = named_record(type)->item->module;
    const Module *from = c->module;
    const Function *body = c->function;
    if (body && body->default_of && same_type(type, body->owner)) {
        from = body->default_of->module;
    }
    if (!visible_from(from, owner, field->declaration)) {
        Syntax *s = c->syntax;
        const Tag visible = tag_of(field->declaration, R_VISIBILITY);
        const char *prefix = access == WRITTEN_FIELD ? "`" : "the field `";
        diagnose(s, (Problem){.span = at,
                              .text = combine(s->arena, prefix, field->name,
                                              privacy(s->arena, owner, visible)),
                              .note_file = &owner->syntax->file,
                              .note_span = field->at->span,
                              .note = "declared here"});
        return false;
    }
    return true;
}
bool check_visibility(Module *from, const Token *at, const Module *owner, const Node *item,
                      const Token *declared) {
    if (visible_from(from, owner, item)) {
        return true;
    }
    const Tag visible = tag_of(item, R_VISIBILITY);
    Syntax *s = from->syntax;
    diagnose(
        s, (Problem){.span = at->span,
                     .text = combine(s->arena, "`", text(s, at), privacy(s->arena, owner, visible)),
                     .note_file = &owner->syntax->file,
                     .note_span = declared->span,
                     .note = "declared here"});
    return false;
}
static const Item *item_of(Module *from, Module *module, const Token *at) {
    Syntax *s = from->syntax;
    const char *name = text(s, at);
    const Item *item = item_named(module, name);
    if (!item || item->module != module || !item->node || item->node == module->root) {
        named(s, at, name, "` is not declared");
        return NULL;
    }
    const size_t before = s->error_count;
    check_visibility(from, at, module, item->node, item->at);
    return before == s->error_count ? item : NULL;
}
const Item *lookup_item(Module *here, const Node *path) {
    Syntax *s = here->syntax;
    const char *name = text(s, path->first);
    const Item *item = item_named(here, name);
    if (!item && implicit_type(name) != LI_NONE) {
        return require_lang(s, here->scope->lang, implicit_type(name), path->first->span,
                            "this names");
    }
    if (!item && (path->kind != N_FIELD || !reserved_name(name))) {
        named(s, path->first, name, "` is not declared");
        return NULL;
    }
    if (item && (path->kind == N_NAME || !item->node)) {
        check_available(here, path->last, item->module, item->node);
        return item;
    }
    if (item && path->kind == N_FIELD && required(path, R_BASE)->kind == N_NAME &&
        item->node->kind == N_FILE) {
        const Item *member = item_of(here, item->module, token_of(path, R_NAME));
        if (member) {
            check_available(here, path->last, member->module, member->node);
        }
        return member;
    }
    const Node *root = path->kind == N_FIELD ? required(path, R_BASE) : path;
    const Span span = span_of(root);
    const char *prefix = copy_text(s->arena, span_text(s, span));
    diagnose(s,
             (Problem){.span = span,
                       .text = combine(s->arena, "`", prefix,
                                       "` is no module: a type, a trait or a value is named after "
                                       "one here, and an associated type after a type parameter")});
    return NULL;
}
static void use_path(Program *program, Module *m, const char *full, const Token *at, Span span) {
    Syntax *s = m->syntax;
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
            const char *skipped = module_omitted(p, name)     ? name
                                  : module_omitted(p, parent) ? parent
                                                              : NULL;
            const char *text = "no module or item is at this path";
            if (skipped) {
                const char *file = combine(s->arena, "src/", skipped, ".hype");
                text = combine(s->arena, "`", join(s->arena, p->folder, file), "` " LEFT_OUT);
            }
            diagnose(s, (Problem){.span = span, .text = text});
        }
    }
    const char *imported = text(s, at);
    check_name(s, at, imported);
    Item *use = insert(m, at, imported);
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
    Syntax *s = m->syntax;
    const char *last = last_part(m->name);
    if (last != m->name) {
        const char *path = copy_text(s->arena, (Text){m->name, (size_t)(last - m->name) - 1});
        Module *parent = module_at(m->scope->package, path);
        const Item *other = parent ? item_named(parent, last) : NULL;
        if (other && other->module == parent && other->node) {
            const char *start = combine(s->arena, "`", last, "` is also the module in `");
            diagnose(parent->syntax,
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
static void collect(LangItems *lang, Package *package, Module *m) {
    Syntax *s = m->syntax;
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
    *scope = (Scope){.package = package, .lang = lang, .capacity = names * 2 + 1};
    scope->marker_tail = &scope->markers;
    scope->slots = NEW(arena, Item, scope->capacity);
    memset(scope->slots, 0, scope->capacity * sizeof(Item));
    Item **next = &scope->first;
    for (const Node *n = nodes; n; n = n->next) {
        if (n->kind == N_USE || n->kind == N_IMPL || n->kind == N_TEST) {
            if (!package->embedded) {
                check_markers(m, m->root, n);
            }
            continue;
        }
        if (n->kind == N_LET) {
            diagnose(s, (Problem){.span = span_of(n),
                                  .text = "a binding outside a function is `comptime`: a program "
                                          "has no global state"});
            continue;
        }
        if (n->kind == N_ASSOC_TYPE) {
            diagnose(s, (Problem){.span = span_of(n),
                                  .text = "an associated type is a trait's or an impl's of one: "
                                          "`comptime Name = …` names a type"});
            continue;
        }
        if (n->kind == N_TRAIT && tag_of(n, R_SAFETY) == V_UNSAFE) {
            check_unsafe(m, token_of(n, R_NAME)->span);
        }
        const Token *at = token_of(n, R_NAME);
        const char *name = text(s, at);
        const size_t before = s->error_count;
        const Lang kind = read_lang(s, n);
        if (kind != LI_NONE) {
            const Item *first = lang->items[kind];
            if (first) {
                redeclared_in(s, at, name, first->module->syntax, first->at);
                continue;
            }
        } else if (before == s->error_count && !check_name(s, at, name)) {
            continue;
        }
        Item *item = insert(m, at, name);
        if (!item) {
            continue;
        }
        item->node = n;
        if (kind != LI_NONE) {
            lang->items[kind] = item;
        }
        if (!package->embedded) {
            check_markers(m, m->root, n);
        }
        *next = item;
        next = &item->next;
        if (n->kind == N_FN) {
            Function *fn = NEW(arena, Function, 1);
            *fn = (Function){.name = item->name, .package = package, .module = m, .node = n};
            item->value.function = fn;
        } else if (n->kind == N_COMPTIME_LET) {
            Constant *value = NEW(arena, Constant, 1);
            *value = (Constant){.item = item};
            item->value.constant = value;
        } else if (n->kind == N_TRAIT || n->kind == N_EFFECT) {
            item->value.trait = declare_trait(arena, item, kind);
        } else if (n->kind == N_STRUCT || n->kind == N_ENUM) {
            Record *record = NEW(arena, Record, 1);
            *record = (Record){.item = item};
            item->value.record = record;
        }
    }
}
static int by_source(const void *left, const void *right) {
    const Item *a = (*(Trait *const *)left)->item, *b = (*(Trait *const *)right)->item;
    if (a->module != b->module) {
        return a->module->index < b->module->index ? -1 : 1;
    }
    return (a->at->span.start > b->at->span.start) - (a->at->span.start < b->at->span.start);
}
static void list_traits(const Module *m) {
    Scope *scope = m->scope;
    size_t count = 0;
    for (size_t i = 0; i < scope->capacity; ++i) {
        const Item *item = &scope->slots[i];
        count += item->node && item->node->kind == N_TRAIT;
    }
    if (!count) {
        return;
    }
    scope->traits = (Trait **)NEW(m->syntax->arena, Trait *, count);
    for (size_t i = 0; i < scope->capacity; ++i) {
        const Item *item = &scope->slots[i];
        if (item->node && item->node->kind == N_TRAIT) {
            scope->traits[scope->trait_count++] = item->value.trait;
        }
    }
    qsort((void *)scope->traits, count, sizeof *scope->traits, by_source);
}
void resolve(Checked *checked) {
    Program *program = checked->program;
    size_t count = 0;
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            m->index = count++;
            collect(&checked->lang, p, m);
            m->scope->checked = checked;
        }
    }
    set_options(program);
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            imports(program, m);
            list_traits(m);
            if (p->built) {
                deprecated_blocks(m);
            }
        }
        Module *main_module = module_at(p, "main");
        const Item *entry = main_module ? item_named(main_module, "main") : NULL;
        if (p->manifest.executable &&
            (!entry || entry->module != main_module || !entry->node || entry->node->kind != N_FN ||
             tag_of(entry->node, R_LINKAGE) == V_EXTERN)) {
            diagnose(&p->manifest.syntax,
                     (Problem){.span = p->manifest.executable_span,
                               .text = module_omitted(p, "main")
                                           ? "`src/main.hype` " LEFT_OUT
                                           : "this names the executable of a program, and the "
                                             "package has no `fn main`"});
        }
    }
}

bool is_lang(Type type, Lang kind) {
    if (!record_if_any(type) || !named_record(type)->item) {
        return false;
    }
    const Item *item = named_record(type)->item;
    const Scope *scope = item->module->scope;
    return scope->lang->items[kind] == item;
}
