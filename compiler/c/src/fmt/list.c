#include "formatter.h"
#include <assert.h>
#include <stdlib.h>

static Mark write_item(Formatter *f, Items of, const Node *node) {
    switch (of) {
    case ARGUMENT:
        return fmt_argument(f, node);
    case ARM:
        return fmt_arm(f, node);
    case FIELD_VALUE:
        return fmt_field_value(f, node);
    case FN_PARAM:
        return node->kind == N_PARAM ? fmt_param(f, node) : fmt_argument(f, node);
    case BORROWED:
        fmt_borrowed_name(f, node);
        return NO_TAIL;
    case CLOSURE_PARAM:
        fmt_closure_param(f, node);
        return NO_TAIL;
    case GENERIC_PARAM:
        return fmt_generic_param(f, node);
    case MEMBER:
        return fmt_member(f, node);
    case PARAM:
        return fmt_param(f, node);
    case USED_NAME:
        (void)fmt_value(f, node);
        return NO_TAIL;
    case VARIANT:
        return fmt_variant(f, node);
    }
    abort();
}

static bool brace(Brackets brackets) {
    return brackets == BRACES || brackets == LINES;
}
static void list_line(Formatter *f, Brackets brackets, bool blank) {
    if (f->substitution) {
        if (brace(brackets)) {
            fmt_space(f);
        }
    } else if (brackets == LINES) {
        fmt_emit(f, blank ? EMPTY_LINE : HARD);
    } else if (brackets == BRACES) {
        fmt_emit(f, blank ? BLANK : PADDED);
    } else {
        fmt_emit(f, SOFT);
    }
}
void fmt_start_list(Formatter *f, Brackets brackets) {
    fmt_trailing(f);
    fmt_indent(f, 1);
    list_line(f, brackets, false);
}
void fmt_between(Formatter *f, Brackets brackets) {
    fmt_trailing(f);
    if (brackets == TIGHT) {
        fmt_line(f, PADDED);
    } else if (brackets == FILLED) {
        fmt_emit(f, f->substitution ? SPACE : FILL);
    } else {
        list_line(f, brackets, fmt_blank_next(f));
    }
}
void fmt_end_list(Formatter *f, Brackets brackets) {
    fmt_last_comments(f);
    fmt_dedent(f, 1);
    list_line(f, brackets, false);
}
void fmt_empty_list(Formatter *f, Brackets brackets) {
    if (fmt_commented(f)) {
        const Mark mark = fmt_open_group(&f->layout, WHOLE);
        fmt_trailing(f);
        fmt_indent(f, 1);
        if (fmt_commented(f)) {
            fmt_emit(f, HARD);
            const Text text = fmt_take_comment(f);
            fmt_piece(f, COMMENT, text);
        }
        fmt_last_comments(f);
        fmt_dedent(f, 1);
        fmt_emit(f, HARD);
        fmt_finish_group(f, mark, NO_TAIL);
    } else if (brace(brackets)) {
        fmt_space(f);
    }
    fmt_take_any(f);
}

Mark fmt_comma_items(Formatter *f, const Node *items, Brackets brackets, Items of) {
    assert(items);
    fmt_start_list(f, brackets);
    Mark tail = NO_TAIL;
    for (const Node *n = items; n; n = n->next) {
        tail = write_item(f, of, n);
        const bool expansion = list_expansion(n);
        if (expansion || !n->next) {
            if (!expansion && !f->substitution) {
                if (brackets == LINES) {
                    fmt_literal(f, ",");
                } else {
                    fmt_emit(f, FINAL_COMMA);
                }
            }
            fmt_skip_comma(f);
        } else {
            fmt_comma(f);
        }
        if (n->next) {
            if (expansion) {
                fmt_between(f, LINES);
            } else {
                fmt_between(f, brackets);
            }
        } else if (expansion && n != items) {
            tail = NO_TAIL;
        }
    }
    fmt_end_list(f, brackets);
    return tail;
}
WrittenList fmt_comma_list(Formatter *f, Kind open, const Node *items, Brackets brackets,
                           Items of) {
    fmt_take(f, open);
    if (!items) {
        fmt_empty_list(f, brackets);
        return (WrittenList){NO_TAIL, NO_TAIL};
    }
    const Mark group = fmt_open_group(&f->layout, WHOLE);
    const Mark tail = fmt_comma_items(f, items, brackets, of);
    fmt_finish_group(f, group, tail);
    fmt_take_any(f);
    return (WrittenList){group, tail};
}
