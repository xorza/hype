#include "path.h"
#include "brought.h"
#include "checker.h"
#include "generics.h"
#include "lang.h"
#include "names.h"
#include "reflection.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "when.h"
#include <stdlib.h>

// Whether `n`, a name, is one that the body or its generics declare, which no other place has.
static bool of_body(const Checker *c, const Node *n) {
    const char *name = token_text(c->syntax, n->first);
    return local_binding(c, name) || turn_named(c, n) || parameter_named(c->generics, name);
}
ItemPath read_module_path(const Module *m, const Node *n) {
    if (n->kind != N_NAME && (n->kind != N_FIELD || required(n, R_BASE)->kind != N_NAME)) {
        return (ItemPath){0};
    }
    const char *name = token_text(m->syntax, n->first);
    const Item *item = item_named(m, name);
    ItemPath path = {.item = item, .at = n->first};
    if (!item) {
        path.kind = implicit_type(name) == LI_NONE ? PATH_UNDECLARED : PATH_LANG;
        return path;
    }
    if (!item->node) {
        return (ItemPath){.kind = PATH_WRONG, .at = n->first};
    }
    const bool is_module = item->node->kind == N_FILE;
    if (n->kind == N_NAME) {
        path.kind = is_module ? PATH_MODULE : PATH_ITEM;
        return path;
    }
    if (!is_module) {
        return (ItemPath){0};
    }
    path.module = item->module;
    path.at = token_of(n, R_NAME);
    path.item = item_named(path.module, token_text(m->syntax, path.at));
    if (!path.item || path.item->module != path.module || !path.item->node ||
        path.item->node->kind == N_FILE) {
        path.item = NULL;
        path.kind = PATH_UNDECLARED;
    } else {
        path.kind = visible_from(m, path.module, path.item->node) ? PATH_ITEM : PATH_UNSEEN;
    }
    return path;
}
ItemPath read_path(const Checker *c, const Node *n) {
    const Node *head = n->kind == N_FIELD ? required(n, R_BASE) : n;
    if (head->kind == N_NAME && of_body(c, head)) {
        return (ItemPath){.kind = PATH_BODY, .at = n->first};
    }
    return read_module_path(c->module, n);
}
const Item *item_at_path(Module *here, const Node *n, ItemPath path) {
    Syntax *s = here->syntax;
    switch (path.kind) {
    case PATH_MODULE:
        return path.item;
    case PATH_ITEM:
        check_available(here, path.at, path.item->module, path.item->node);
        return path.item;
    case PATH_UNSEEN:
        check_visibility(here, path.at, path.module, path.item->node, path.item->at);
        return NULL;
    case PATH_LANG:
        return require_lang(s, here->scope->lang, implicit_type(token_text(s, path.at)),
                            path.at->span, "this names");
    case PATH_WRONG:
        return NULL;
    case PATH_UNDECLARED:
    case PATH_NOTHING: {
        // Of more names than two the first is told of, where nothing declares it.
        const Token *at = path.at ? path.at : n->first;
        const char *name = token_text(s, at);
        const bool declared = !path.at && (at->kind != T_IDENT || item_named(here, name));
        if (declared || (n->kind == N_FIELD && at == n->first && reserved_name(name))) {
            no_module(s, n->kind == N_FIELD ? required(n, R_BASE) : n);
        } else if (at == n->first && reserved_name(name)) {
            diagnose(s, (Problem){.span = at->span, .text = "expected a type"});
        } else if (at == n->first) {
            not_declared(here, at);
        } else {
            diagnose(s, (Problem){.span = at->span,
                                  .text = combine(s->arena, "`", name, "` is not declared")});
        }
        return NULL;
    }
    case PATH_BODY:
        break;
    }
    abort();
}
