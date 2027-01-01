#include "checked.h"
#include "base/arena.h"
#include "lang.h"
#include "program.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "ty.h"
#include <string.h>

size_t name_hash(const char *name) {
    size_t hash = 0;
    for (const char *s = name; *s; s++) {
        hash = hash * 31U + (unsigned char)*s;
    }
    return hash;
}

bool is_lang(Type type, Lang kind) {
    if (!record_if_any(type) || !named_record(type)->item) {
        return false;
    }
    const Item *item = named_record(type)->item;
    const Scope *scope = item->module->scope;
    return scope->lang->items[kind] == item;
}

const char *module_path(Arena *arena, const Module *module) {
    char *path = copy_text(arena, (Text){.data = module->name, .length = strlen(module->name)});
    for (char *s = path; *s; s++) {
        if (*s == '/') {
            *s = '.';
        }
    }
    return path;
}

static const char *qualified_module(Arena *arena, const Checked *checked, const Module *module) {
    const Package *package = module->scope->package;
    const char *path = module_path(arena, module);
    return !package->manifest.name || (checked->built == 1 && package->role == ROLE_BUILT)
               ? path
               : COMBINE(arena, package->manifest.name, "/", path);
}

const char *qualified_name(Arena *arena, const Checked *checked, const Module *module,
                           const char *identifier) {
    return COMBINE(arena, qualified_module(arena, checked, module), ".", identifier);
}

const Node *trait_item(const Trait *trait, const char *name) {
    const Item *item = trait->item;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if ((n->kind == N_FN || n->kind == N_ASSOC_TYPE) && !extern_function(n) &&
            equals(spelling(item->module->syntax, token_of(n, R_NAME)), name)) {
            return n;
        }
    }
    return NULL;
}

bool is_effect(const Trait *trait) {
    return trait && trait->item->node->kind == N_EFFECT;
}

bool operation(const Function *f) {
    return is_effect(f->trait) || (f->implementation && is_effect(f->implementation->header.trait));
}

bool has_receiver(const Function *f) {
    return f->owner.name && f->arity && !strcmp(f->params[0].name, "self");
}

size_t written_arity(const Function *f) {
    return f->arity - f->effects.passed - (f->panics_at_caller ? 1U : 0U);
}

void enqueue(Checked *checked, Function *f) {
    *checked->tail = f;
    f->index = checked->count++;
    checked->tail = &f->next;
}

void finish_body(Checked *checked, Function *f) {
    *checked->body_tail = f;
    checked->body_tail = &f->next_body;
    for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
        if (f->invalid) {
            inner->invalid = true;
        }
        *checked->body_tail = inner;
        checked->body_tail = &inner->next_body;
    }
}
