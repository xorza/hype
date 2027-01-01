#include "node.h"
#include "base/arena.h"
#include "source/source.h"
#include "source/text.h"
#include "token.h"
#include <assert.h>
#include <stdlib.h>

Span span_of(const Node *node) {
    return (Span){.start = node->first->span.start, .end = node->last->span.end};
}

const char *node_text(Arena *arena, const Syntax *s, const Node *node) {
    while (node->kind == N_PAREN) {
        node = required(node, R_INNER);
    }
    const Span span = span_of(node);
    return copy_text(
        arena, (Text){.data = s->file.text.data + span.start, .length = span.end - span.start});
}

static const Field *lookup(const Node *node, Role role, FieldKind kind) {
    size_t i = 0;
    while (i < node->count && (node->fields[i].role != role || node->fields[i].kind != kind)) {
        ++i;
    }
    if (i == node->count) {
        abort();
    }
    return &node->fields[i];
}

const Token *token_of(const Node *node, Role role) {
    return lookup(node, role, TOKEN)->value.token;
}

Tag tag_of(const Node *node, Role role) {
    return lookup(node, role, TAG)->value.tag;
}

const Node *child_if_any(const Node *node, Role role) {
    for (size_t i = 0; i < node->count; i++) {
        const Field *const f = &node->fields[i];
        if (f->role == role) {
            assert(f->kind == CHILD || f->kind == LIST);
            return f->value.node;
        }
    }
    return NULL;
}

const Node *unnamed_list(const Node *n) {
    if (n->kind != N_TUPLE) {
        return NULL;
    }
    const Node *first = child(n, R_FIELDS);
    for (const Node *p = first; p; p = p->next) {
        if (p->kind == N_LABELED || p->kind == N_REST) {
            return NULL;
        }
    }
    return first;
}

const Node *index_list(const Node *arg) {
    const Node *first = arg->kind == N_ARRAY ? child(arg, R_ITEMS) : unnamed_list(arg);
    return first && first->next ? first : NULL;
}

const Node *child(const Node *node, Role role) {
    size_t i = 0;
    while (i < node->count && node->fields[i].role != role) {
        ++i;
    }
    if (i == node->count) {
        abort();
    }
    assert(node->fields[i].kind == CHILD || node->fields[i].kind == LIST);
    return node->fields[i].value.node;
}

const Node *required(const Node *node, Role role) {
    const Node *value = child(node, role);
    if (!value) {
        abort();
    }
    return value;
}

const Node *only_expression(const Node *n) {
    const Node *held = n->kind == N_BLOCK ? child(n, R_STATEMENTS) : NULL;
    const bool alone = held && !held->next && held->kind > N_DEFER && held->kind != N_ERROR;
    return alone ? held : NULL;
}
