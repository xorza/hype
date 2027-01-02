#include "scope.h"
#include "base/arena.h"
#include "lang.h"
#include "made_functions.h"
#include "manifest/manifest.h"
#include "marker_kind.h"
#include "options.h"
#include "reflection.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/made_for.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include "warnings.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static void named(Syntax *s, const Token *at, const char *name, const char *reason) {
    diagnose(s, (Problem){.span = at->span, .text = COMBINE(s->arena, "`", name, reason)});
}
void redeclared_in(Syntax *s, const Token *at, const char *name, const Syntax *other,
                   const Token *previous) {
    const MadeFor *turns = made_for(at), *first = made_for(previous);
    if (turns) {
        // What a loop makes is after all that is written, so it is never the first alone.
        const char *note =
            first ? COMBINE(s->arena, "the first is here, ", turns_text(s->arena, first))
                  : "the first is here";
        diagnose(s, with_note(s->arena,
                              (Problem){.span = at->span,
                                        .text = COMBINE(
                                            s->arena, "`", name, "`, which a loop makes ",
                                            turns_text(s->arena, turns), ", is already declared")},
                              note_at(other, previous->span, note)));
        return;
    }
    diagnose(s, with_note(s->arena,
                          (Problem){.span = at->span,
                                    .text = COMBINE(s->arena, "`", name, "` is already declared")},
                          note_at(other, previous->span, "the first is here")));
}
void redeclared(Syntax *s, const Token *at, const char *name, const Token *previous) {
    redeclared_in(s, at, name, s, previous);
}
void check_unsafe(Module *module, Span at) {
    if (unsafe_refused(&module->scope->package->manifest)) {
        diagnose(module->syntax, (Problem){.span = at,
                                           .text = "this package does not allow unsafe code: its "
                                                   "manifest does not say `has_unsafe: true`"});
    }
}
// Whether `name` is the language's, and no item of a library stands for it.
static bool own_name(const char *name) {
    return primitive(name).kind != UNKNOWN || !strcmp(name, "Array") || !strcmp(name, "Self");
}
bool reserved_name(const char *name) {
    return own_name(name) || implicit_type(name) != LI_NONE ||
           implicit_variant((Text){.data = name, .length = strlen(name)}) != LI_NONE;
}
static void name_of_language(Syntax *s, const Token *at, const char *name) {
    named(s, at, name, "` is the language's name, and a program cannot declare it");
}
bool check_name(Syntax *s, const Token *at, const char *name) {
    if (reserved_name(name)) {
        name_of_language(s, at, name);
        return false;
    }
    return true;
}
bool refused_member(Syntax *s, const Node *n) {
    const Token *token = token_of(n, R_NAME);
    // A name that is put together is no keyword, and that is all it may not be.
    const bool is_made = child_if_any(n, R_MADE_NAME) != NULL;
    return extern_function(n) || (!is_made && reserved_name(token_text(s, token))) ||
           (n->kind == N_COMPTIME_LET && type_property(spelling(s, token)));
}
bool check_member(Syntax *s, const Node *n, const char *name) {
    const Token *token = token_of(n, R_NAME);
    if (extern_function(n)) {
        diagnose(s, (Problem){.span = token->span,
                              .text = "an `impl` block holds no `extern` function: it is written "
                                      "beside the block"});
        return false;
    }
    if (refused_member(s, n)) {
        name_of_language(s, token, name);
        return false;
    }
    return true;
}
static Item *slot(const Scope *scope, const char *name) {
    assert(scope->capacity);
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
bool file_declares(const Module *module, const char *name) {
    return slot(module->scope, name)->name != NULL;
}
static const Item *prelude_item(const LangItems *lang, const char *name) {
    for (const PreludeItem *p = lang->prelude; p; p = p->next) {
        if (!strcmp(p->item->name, name)) {
            return p->item;
        }
    }
    return NULL;
}
const Item *item_named(const Module *module, const char *name) {
    if (!module->scope) {
        return NULL;
    }
    const Item *item = slot(module->scope, name);
    if (item->name) {
        // One that a module declares itself is a lang item, and may be another than the program's.
        return item;
    }
    const LangItems *lang = module->scope->lang;
    const Lang implicit = implicit_type(name);
    return implicit == LI_NONE ? prelude_item(lang, name) : lang->items[implicit];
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
    return (Text){.data = m->name, .length = slash ? (size_t)(slash - m->name) : 0};
}
static bool within(Text root, const char *name) {
    return !root.length || (!strncmp(root.data, name, root.length) &&
                            (!name[root.length] || name[root.length] == '/'));
}
const char *privacy(Arena *arena, const Module *owner, Tag visible) {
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
        return COMBINE(arena, "` is private to `", name, "` and the modules under it");
    }
    return "` is private to its module";
}
static Tag with_item(const Item *item, Tag outer) {
    const Tag visible = tag_of(item->node, R_VISIBILITY);
    return visible < outer ? visible : outer;
}
static Tag exposure_of_type(Type type, Tag outer) {
    if (bound_if_any(type)) {
        outer = with_item(object_bound(type)->trait->item, outer);
    } else if (record_if_any(type) && named_record(type)->item) {
        outer = with_item(named_record(type)->item, outer);
    }
    for (size_t i = 0; i < part_count(type) && outer > V_PRIVATE; ++i) {
        outer = exposure_of_type(type_part(type, i), outer);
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
        while (!is_local(module->syntax, keyword)) {
            keyword++;
        }
        diagnose(module->syntax,
                 (Problem){.span = keyword->span,
                           .text = "no module is above this one, so `local` is `pub`: write that"});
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
    const char *name = exposed == V_EXPORTED ? "export" : exposed == V_PACKAGE ? "pub" : "local";
    diagnose(s, with_note(s->arena,
                          (Problem){.span = at->span,
                                    .text = COMBINE(s->arena, "`", item->name,
                                                    privacy(s->arena, item->module, own),
                                                    ", and what is `", name, "` names it")},
                          note_at(item->module->syntax, token_of(item->node, R_NAME)->span,
                                  "declared here")));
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
bool check_visibility(Module *from, const Token *at, const Module *owner, const Node *item,
                      const Token *declared) {
    if (visible_from(from, owner, item)) {
        return true;
    }
    const Tag visible = tag_of(item, R_VISIBILITY);
    Syntax *s = from->syntax;
    diagnose(s, with_note(s->arena,
                          (Problem){.span = at->span,
                                    .text = COMBINE(s->arena, "`", token_text(s, at),
                                                    privacy(s->arena, owner, visible))},
                          note_at(owner->syntax, declared->span, "declared here")));
    return false;
}
static const Item *item_of(Module *from, Module *module, const Token *at) {
    Syntax *s = from->syntax;
    const char *name = token_text(s, at);
    const Item *item = item_named(module, name);
    if (!item || item->module != module || !item->node || item->node == module->root) {
        named(s, at, name, "` is not declared");
        return NULL;
    }
    return check_visibility(from, at, module, item->node, item->at) ? item : NULL;
}
void no_module(Syntax *s, const Node *base) {
    const Span span = span_of(base);
    const char *prefix = copy_text(s->arena, span_text(s, span));
    diagnose(s,
             (Problem){.span = span,
                       .text = COMBINE(s->arena, "`", prefix,
                                       "` is no module: a type, a trait or a value is named after "
                                       "one here, and an associated type after a type parameter")});
}
static void use_path(Program *program, Module *m, const char *full, const Token *at, Span span) {
    Syntax *s = m->syntax;
    Package *p = m->scope->package;
    const char *slash = strchr(full, '/');
    const char *name = full;
    if (slash) {
        const Text first = {.data = full, .length = (size_t)(slash - full)};
        Package *library = library_seen(program, p, first);
        if (library) {
            p = library;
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
            last == name
                ? ""
                : copy_text(s->arena, (Text){.data = name, .length = (size_t)(last - name) - 1});
        Module *owner = module_at(p, parent);
        if (owner) {
            target = item_of(m, owner, at);
        } else if (p->manifest.state == MANIFEST_READ) {
            // Else it may lead to a dependency, which a manifest with an error does not say.
            diagnose(s, (Problem){.span = span, .text = "no module or item is at this path"});
        }
    }
    const char *imported = token_text(s, at);
    if (target && target == prelude_item(m->scope->lang, imported)) {
        named(s, at, imported, "` needs no `use`: every file sees it");
        return;
    }
    // Where the name is the language's, it stays what the language has it be.
    Item *use = check_name(s, at, imported) ? insert(m, at, imported) : NULL;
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
        const char *path =
            copy_text(s->arena, (Text){.data = m->name, .length = (size_t)(last - m->name) - 1});
        Module *parent = module_at(m->scope->package, path);
        const Item *other = parent ? item_named(parent, last) : NULL;
        if (other && other->module == parent && other->node) {
            diagnose(parent->syntax,
                     (Problem){.span = other->at->span,
                               .text = COMBINE(s->arena, "`", last, "` is also the module in `",
                                               s->file.path, "`")});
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
// Has every file see `item`, where a marker of it says so.
static void read_prelude(LangItems *lang, const Package *package, const Item *item) {
    Syntax *s = item->module->syntax;
    for (const Node *a = child_if_any(item->node, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(s, a) != MARK_PRELUDE) {
            continue;
        }
        const Item *first = prelude_item(lang, item->name);
        if (package->library != LIBRARY_CORE || tag_of(item->node, R_VISIBILITY) != V_EXPORTED) {
            misplaced_marker(s, a);
        } else if (first) {
            redeclared_in(s, item->at, item->name, first->module->syntax, first->at);
        } else {
            PreludeItem *added = NEW(s->arena, PreludeItem, 1);
            *added = (PreludeItem){.item = item, .next = lang->prelude};
            lang->prelude = added;
        }
        return;
    }
}
static const char *wrong_comptime_fn(const Node *n, bool of_trait) {
    return of_trait
               ? "a function of a trait or an effect is no `comptime fn`, as a call does not say "
                 "which one runs"
           : tag_of(n, R_LINKAGE) == V_EXTERN
               ? "a `comptime fn` is no `extern` one, as another language is met only in a program"
           : tag_of(n, R_ASYNCNESS) == V_ASYNC
               ? "a `comptime fn` is no `async` one, as nothing waits while a program is compiled"
           : child(n, R_EFFECTS)
               ? "a `comptime fn` uses no effect, as what runs while a program is "
                 "compiled has none"
               : NULL;
}
static const char *wrong_gpu_fn(const Node *n, bool of_effect) {
    return of_effect ? "an operation of an effect is no `gpu fn`, as a program carries it out"
           : tag_of(n, R_LINKAGE) == V_EXTERN
               ? "a `gpu fn` is no `extern` one, as no other language calls it"
           : tag_of(n, R_ASYNCNESS) == V_ASYNC
               ? "a `gpu fn` is no `async` one, as a thread of a GPU runs to its end"
           : tag_of(n, R_SAFETY) == V_UNSAFE
               ? "a `gpu fn` is no `unsafe` one: what it counts on it says by `test_assert`"
           : child(n, R_EFFECTS) ? NO_GPU_EFFECT
                                 : NULL;
}
// Tells of a `comptime fn` or a `gpu fn` that is something beside it which none is, as it is
// written in `parent`, where that is not `NULL`.
static void check_stage(Syntax *s, const Node *n, const Node *parent) {
    const Tag stage = n->kind == N_FN ? tag_of(n, R_STAGE) : V_ANY;
    if (stage == V_ANY) {
        return;
    }
    const bool of_trait = parent && (parent->kind != N_IMPL || child(parent, R_IMPLEMENTED));
    const char *message = stage == V_GPU ? wrong_gpu_fn(n, parent && parent->kind == N_EFFECT)
                                         : wrong_comptime_fn(n, of_trait);
    if (message) {
        diagnose(s, (Problem){.span = token_of(n, R_NAME)->span, .text = message});
    }
}
// The same of each that is written in an `impl`, a trait or an effect. An `extern` one is none
// there.
static void check_member_stages(Syntax *s, const Node *parent) {
    for (const Node *n = child(parent, R_ITEMS); n; n = n->next) {
        if (n->kind == N_FN && tag_of(n, R_LINKAGE) != V_EXTERN) {
            check_stage(s, n, parent);
        }
        const Written *looped = takes_loops(parent) ? written_in_loops(s->arena, n) : NULL;
        for (const Written *w = looped; w; w = w->next) {
            if (w->node->kind == N_FN && !extern_function(w->node)) {
                check_stage(s, w->node, parent);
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
    scope->slots = NEW(arena, Item, scope->capacity);
    memset(scope->slots, 0, scope->capacity * sizeof(Item));
    Item **next = &scope->first;
    for (const Node *n = nodes; n; n = n->next) {
        if (n->kind == N_USE || n->kind == N_IMPL || n->kind == N_TEST) {
            if (n->kind == N_IMPL) {
                check_member_stages(s, n);
            }
            if (package->role != ROLE_EMBEDDED) {
                check_markers(m, m->root, n);
            }
            continue;
        }
        if (n->kind == N_COMPTIME_CHECK) {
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
        check_stage(s, n, NULL);
        if (n->kind == N_FN && tag_of(n, R_LINKAGE) == V_EXTERN &&
            tag_of(n, R_ASYNCNESS) == V_ASYNC && tag_of(n, R_STAGE) == V_ANY) {
            diagnose(s, (Problem){.span = at->span,
                                  .text = "an external function is no `async` one: "
                                          "it is called as C calls a function, and holds its "
                                          "thread until it returns"});
        }
        const char *name = token_text(s, at);
        const size_t before = s->problems.error_count;
        const Lang kind = read_lang(s, n);
        if (kind != LI_NONE) {
            const Item *first = lang->items[kind];
            if (first) {
                redeclared_in(s, at, name, first->module->syntax, first->at);
                continue;
            }
        } else if ((before == s->problems.error_count || own_name(name)) &&
                   !check_name(s, at, name)) {
            continue;
        }
        Item *item = insert(m, at, name);
        if (!item) {
            continue;
        }
        item->node = n;
        if (n->kind == N_TRAIT || n->kind == N_EFFECT) {
            check_member_stages(s, n);
        }
        if (kind != LI_NONE) {
            lang->items[kind] = item;
        }
        read_prelude(lang, package, item);
        if (package->role != ROLE_EMBEDDED) {
            check_markers(m, m->root, n);
        }
        *next = item;
        next = &item->next;
        if (n->kind == N_FN || n->kind == N_EXTERN_LET) {
            Function *fn = NEW(arena, Function, 1);
            *fn = (Function){
                .index = SIZE_MAX, .name = item->name, .package = package, .module = m, .node = n};
            item->value.function = fn;
        } else if (n->kind == N_COMPTIME_LET) {
            Constant *value = NEW(arena, Constant, 1);
            *value = (Constant){.item = item};
            item->value.constant = value;
        } else if (n->kind == N_TRAIT || n->kind == N_EFFECT) {
            item->value.trait = declare_trait(arena, item, kind);
        } else if (n->kind == N_EFFECT_SET) {
            item->value.set = NEW(arena, EffectSet, 1);
            *item->value.set = (EffectSet){.state = SET_UNREAD};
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
// The next trait from `p` on that has its name in the file of `m`.
static const PreludeItem *prelude_trait(const Module *m, const PreludeItem *p) {
    while (p && (p->item->node->kind != N_TRAIT || item_named(m, p->item->name) != p->item)) {
        p = p->next;
    }
    return p;
}
static void list_traits(const Module *m) {
    Scope *scope = m->scope;
    const PreludeItem *prelude = scope->lang->prelude;
    size_t count = 0;
    for (size_t i = 0; i < scope->capacity; ++i) {
        const Item *item = &scope->slots[i];
        count += item->node && item->node->kind == N_TRAIT;
    }
    for (const PreludeItem *p = prelude_trait(m, prelude); p; p = prelude_trait(m, p->next)) {
        count++;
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
    for (const PreludeItem *p = prelude_trait(m, prelude); p; p = prelude_trait(m, p->next)) {
        scope->traits[scope->trait_count++] = p->item->value.trait;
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
            if (p->role == ROLE_BUILT) {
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
                               .text = "this names the executable of a program, and the "
                                       "package has no `fn main`"});
        }
    }
}
