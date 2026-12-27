#include "formatter.h"
#include "names.h"
#include <stdlib.h>
#include <string.h>

typedef struct {
    Text *entries;
    size_t count, capacity;
} Texts;
typedef struct {
    const Syntax *before, *after;
} Sides;

static void add_text(Arena *arena, Texts *texts, Text text) {
    if (texts->count == texts->capacity) {
        texts->capacity = texts->capacity ? texts->capacity * 2 : 8;
        Text *entries = NEW(arena, Text, texts->capacity);
        if (texts->count) {
            memcpy(entries, texts->entries, texts->count * sizeof(Text));
        }
        texts->entries = entries;
    }
    texts->entries[texts->count++] = text;
}
static void sort_from(Texts *texts, size_t start) {
    if (start < texts->count) {
        qsort(texts->entries + start, texts->count - start, sizeof(Text), fmt_compare_text);
    }
}
static size_t common(Texts a, Texts b) {
    size_t i = 0;
    while (i < a.count && i < b.count && !fmt_compare_text(&a.entries[i], &b.entries[i])) {
        i++;
    }
    return i;
}
typedef enum { ORDERED, IMPORTS, DERIVES } Order;
static Order order_of(const Syntax *s, const Node *node, NodeKind parent) {
    if (node && node->kind == N_USE && parent == N_FILE) {
        return IMPORTS;
    }
    return node && fmt_derived(s, node) ? DERIVES : ORDERED;
}
static Texts paths(const Syntax *s, const Node **item, Order order, NodeKind parent) {
    Texts result = {0};
    do {
        const Names names = fmt_names_of(s, *item);
        for (size_t i = 0; i < names.count; ++i) {
            const Text path = fmt_path_of(s->arena, names.module, names.names[i]);
            add_text(s->arena, &result, path);
        }
        *item = (*item)->next;
    } while (order_of(s, *item, parent) == order);
    sort_from(&result, 0);
    return result;
}
static const Node *different_node(const Sides *sides, const Node *a, const Node *b);

static const Node *different_list(const Sides *sides, const Node *parent, const Node *a,
                                  const Node *b) {
    while (a && b) {
        const Order order = order_of(sides->before, a, parent->kind);
        if (order != order_of(sides->after, b, parent->kind)) {
            return a;
        }
        if (order == ORDERED) {
            const Node *different = different_node(sides, a, b);
            if (different) {
                return different;
            }
            a = a->next;
            b = b->next;
        } else {
            const Node *start = a;
            const Texts left = paths(sides->before, &a, order, parent->kind);
            const Texts right = paths(sides->after, &b, order, parent->kind);
            if (left.count != right.count || common(left, right) != left.count) {
                return start;
            }
        }
    }
    return a ? a : b ? parent : NULL;
}

static bool same_token(const Sides *sides, const Token *a, const Token *b) {
    if (!a || !b) {
        return !a && !b;
    }
    Text left = spelling(sides->before, a);
    Text right = spelling(sides->after, b);
    if (a->kind == T_DOC || a->kind == T_MODULE_DOC) {
        left = fmt_trim_right(left);
        right = fmt_trim_right(right);
    }
    return a->kind == b->kind && !fmt_compare_text(&left, &right);
}
static const Node *different_node(const Sides *sides, const Node *a, const Node *b) {
    if (a->kind != b->kind || a->count != b->count) {
        return a;
    }
    if (!a->count && a->kind != N_LINE_END && a->kind != N_UNIT &&
        !same_token(sides, a->first, b->first)) {
        return a;
    }
    for (size_t i = 0; i < a->count; ++i) {
        const Field *x = &a->fields[i], *y = &b->fields[i];
        if (x->kind != y->kind || x->role != y->role) {
            return a;
        }
        switch (x->kind) {
        case TOKEN:
            if (!same_token(sides, x->value.token, y->value.token)) {
                return a;
            }
            break;
        case TAG:
            if (x->value.tag != y->value.tag) {
                return a;
            }
            break;
        case LIST:
        case CHILD: {
            const Node *different = different_list(sides, a, x->value.node, y->value.node);
            if (different) {
                return different;
            }
            break;
        }
        case END_FIELDS:
            abort();
        }
    }
    return NULL;
}
static Texts all_comments(const Syntax *s, const Node *root) {
    Texts result = {0};
    const Node *item = child(root, R_ITEMS);
    size_t start = SIZE_MAX;
    Formatter f = {.source = s};
    fmt_reach(&f, s->tokens);
    for (;;) {
        while (fmt_commented(&f)) {
            const Text text = fmt_take_comment(&f);
            add_text(s->arena, &result, text);
        }
        if (f.next->kind == T_EOF) {
            break;
        }
        if (item && item->first == f.next) {
            if (item->kind == N_USE) {
                if (start == SIZE_MAX) {
                    start = result.count;
                }
            } else if (start != SIZE_MAX) {
                sort_from(&result, start);
                start = SIZE_MAX;
            }
            item = item->next;
        }
        fmt_advance(&f);
    }
    sort_from(&result, start);
    return result;
}
FormatResult fmt_verify_format(const Syntax *source, const Node *root, Text formatted) {
    Syntax after = {.arena = source->arena,
                    .file = source_make(source->arena, source->file.path, formatted)};
    const Grammar grammar = root->kind == N_MANIFEST ? MANIFEST : MODULE;
    const Node *again = parse(&after, grammar);
    if (after.error_count) {
        return (FormatResult){FORMAT_ERRORS, root->first->span.start};
    }
    const Sides sides = {source, &after};
    const Node *different = different_node(&sides, root, again);
    if (different) {
        return (FormatResult){FORMAT_TREE, different->first->span.start};
    }
    const Texts left = all_comments(source, root);
    const Texts right = all_comments(&after, again);
    const size_t i = common(left, right);
    if (i != left.count || i != right.count) {
        const size_t at = i < left.count ? (size_t)(left.entries[i].data - source->file.text.data)
                                         : source->file.text.length;
        return (FormatResult){FORMAT_COMMENTS, (uint32_t)at};
    }
    return (FormatResult){.kind = FORMATTED};
}
