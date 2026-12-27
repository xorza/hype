#include "names.h"
#include <assert.h>
#include <string.h>

int fmt_compare_text(const void *a, const void *b) {
    const Text *left = a, *right = b;
    const size_t n = left->length < right->length ? left->length : right->length;
    const int order = n ? memcmp(left->data, right->data, n) : 0;
    if (order) {
        return order;
    }
    return (left->length > right->length) - (left->length < right->length);
}

const Node *fmt_derived(const Syntax *s, const Node *attribute) {
    if (attribute->kind != N_ATTRIBUTE) {
        return NULL;
    }
    const Node *call = required(attribute, R_VALUE);
    if (call->kind != N_CALL) {
        return NULL;
    }
    const Node *callee = required(call, R_CALLEE);
    if (callee->kind != N_NAME || !equals(spelling(s, callee->first), "derive")) {
        return NULL;
    }
    const Node *traits = child(call, R_ARGS);
    for (const Node *n = traits; n; n = n->next) {
        const Node *base = n;
        while (base->kind == N_FIELD) {
            base = required(base, R_BASE);
        }
        if (base->kind != N_NAME) {
            return NULL;
        }
    }
    return traits;
}
Text fmt_path_of(Arena *arena, Text module, Text name) {
    if (!module.length) {
        return name;
    }
    char *path = NEW(arena, char, module.length + name.length);
    memcpy(path, module.data, module.length);
    memcpy(path + module.length, name.data, name.length);
    return (Text){path, module.length + name.length};
}
static Text path_text(const Syntax *s, const Node *node) {
    if (node->first == node->last) {
        return spelling(s, node->first);
    }
    Buffer path = {.arena = s->arena};
    for (const Token *t = node->first; t <= node->last; ++t) {
        if (t->kind != T_NL) {
            append(&path, spelling(s, t));
        }
    }
    return (Text){path.data, path.length};
}
Names fmt_names_of(const Syntax *s, const Node *node) {
    Names result = {0};
    const Node *list = NULL;
    if (node->kind == N_USE) {
        const Node *module = required(node, R_PATH);
        list = child(node, R_NAMES);
        if (!list) {
            result.names = NEW(s->arena, Text, 1);
            result.count = 1;
            result.names[0] = spelling(s, module->last);
            module = child(module, R_BASE);
        }
        if (module) {
            const Text path = path_text(s, module);
            result.module = fmt_path_of(s->arena, path, (Text){".", 1});
        }
        if (!list) {
            return result;
        }
    } else {
        list = fmt_derived(s, node);
        assert(list);
    }
    size_t count = 0;
    for (const Node *n = list; n; n = n->next) {
        count++;
    }
    result.names = NEW(s->arena, Text, count);
    for (const Node *n = list; n; n = n->next) {
        result.names[result.count++] = path_text(s, n);
    }
    return result;
}
