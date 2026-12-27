#include "formatter.h"
#include <stdlib.h>
#include <string.h>

// The links of a chain stay while its arguments are written, which have chains of their own.
static void link_node(Formatter *f, const Node *node) {
    if (f->count == f->capacity) {
        const size_t capacity = f->capacity ? f->capacity * 2 : 16;
        const Node **links = (const Node **)NEW(f->layout.arena, Node *, capacity);
        if (f->count) {
            memcpy((void *)links, (const void *)f->links, f->count * sizeof(*links));
        }
        f->links = links;
        f->capacity = capacity;
    }
    f->links[f->count++] = node;
}

static bool same_level(const Node *root, const Node *left) {
    if (left->kind != N_BINARY && left->kind != N_IS) {
        return false;
    }
    const Tag a = root->kind == N_IS ? V_EQ : tag_of(root, R_OP);
    const Tag b = left->kind == N_IS ? V_EQ : tag_of(left, R_OP);
    return same_power(a, b);
}
Mark fmt_terms(Formatter *f, const Node *node, size_t levels) {
    const Mark mark = fmt_begin_group(f);
    const size_t start = f->count;
    const Node *left = node;
    do {
        link_node(f, left);
        left = required(left, left->kind == N_IS ? R_VALUE : R_LHS);
    } while (same_level(node, left));
    (void)fmt_value(f, left);
    fmt_indent(f, levels);
    Mark tail = NO_TAIL;
    while (f->count > start) {
        const Node *part = f->links[--f->count];
        fmt_space(f);
        fmt_take_any(f);
        fmt_line(f, PADDED);
        tail = fmt_expression(f, required(part, part->kind == N_IS ? R_PATTERN : R_RHS), AS_VALUE);
    }
    fmt_dedent(f, levels);
    fmt_finish_group(f, mark, tail);
    return tail;
}
static const Node *inside(const Node *node) {
    switch (node->kind) {
    case N_CALL:
        return required(node, R_CALLEE);
    case N_BRACKET:
    case N_FIELD:
        return required(node, R_BASE);
    case N_TRY:
    case N_AWAIT:
        return required(node, R_VALUE);
    default:
        return NULL;
    }
}
static const Token *dot_name(const Node *node) {
    return node->kind == N_FIELD ? token_of(node, R_NAME) : NULL;
}
static size_t first_call(const Formatter *f, size_t start, const Node *base) {
    size_t first = f->count;
    for (size_t i = start; i + 1 < f->count; ++i) {
        if (!dot_name(f->links[i]) || f->links[i + 1]->kind != N_CALL) {
            continue;
        }
        if (first == f->count) {
            first = i;
            continue;
        }
        size_t of = first;
        if (of > start && f->links[of - 1]->kind == N_BRACKET) {
            of--;
        }
        const Token *name = of > start             ? dot_name(f->links[of - 1])
                            : base->kind == N_NAME ? base->first
                                                   : NULL;
        if (name) {
            const char initial = f->source->file.text.data[name->span.start];
            if (initial >= 'A' && initial <= 'Z') {
                for (size_t j = first + 2; j <= i; ++j) {
                    if (dot_name(f->links[j])) {
                        return j;
                    }
                }
            }
        }
        return first;
    }
    return f->count;
}
static size_t first_dot(const Formatter *f, size_t start, const Node *base) {
    const size_t first = first_call(f, start, base);
    for (size_t i = start; i < first; ++i) {
        const Node *link = f->links[i];
        const Token *name = link->kind == N_AWAIT ? link->last - 2 : dot_name(link);
        if (name && fmt_after_comment(f->source, name - 1)) {
            return i;
        }
    }
    return first;
}
void fmt_postfix(Formatter *f, const Node *node) {
    const size_t start = f->count;
    const Node *base = node;
    for (const Node *next = inside(base); next; next = inside(base)) {
        link_node(f, base);
        base = next;
    }
    const size_t end = f->count;
    for (size_t i = 0; i < (end - start) / 2; ++i) {
        const Node *saved = f->links[start + i];
        f->links[start + i] = f->links[end - 1 - i];
        f->links[end - 1 - i] = saved;
    }
    const size_t first = first_dot(f, start, base);
    const Mark mark = first < end ? fmt_begin_group(f) : NO_TAIL;
    (void)fmt_value(f, base);
    Mark tail = NO_TAIL;
    for (size_t i = start; i < end; ++i) {
        if (i == first) {
            fmt_indent(f, 1);
        }
        const Node *link = f->links[i];
        switch (link->kind) {
        case N_CALL: {
            const WrittenList list = fmt_comma_list(f, T_LP, child(link, R_ARGS), TIGHT, ARGUMENT);
            tail = list.tail;
            break;
        }
        case N_BRACKET:
            (void)fmt_comma_list(f, T_LB, child(link, R_ARGS), TIGHT, ARGUMENT);
            tail = NO_TAIL;
            break;
        case N_FIELD:
            if (i >= first) {
                fmt_line(f, SOFT);
            }
            fmt_take(f, T_DOT);
            fmt_take_any(f);
            tail = NO_TAIL;
            break;
        case N_TRY:
            fmt_take(f, T_QUESTION);
            break;
        case N_AWAIT:
            fmt_take(f, T_DOT);
            fmt_take(f, T_AWAIT);
            fmt_take(f, T_LP);
            fmt_take(f, T_RP);
            break;
        default:
            abort();
        }
    }
    if (mark != NO_TAIL) {
        fmt_dedent(f, 1);
        fmt_finish_group(f, mark, tail);
    }
    f->count = start;
}
