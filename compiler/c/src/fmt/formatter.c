#include "formatter.h"
#include <assert.h>
#include <string.h>

Text fmt_trim_right(Text text) {
    while (text.length) {
        const char ch = text.data[text.length - 1];
        if (ch != ' ' && (ch < '\t' || ch > '\r')) {
            break;
        }
        text.length--;
    }
    return text;
}
bool fmt_after_comment(const Syntax *syntax, const Token *token) {
    const Token *previous = token;
    while (previous > syntax->tokens) {
        previous--;
        if (previous->kind != T_NL) {
            const size_t start = previous->span.end;
            return memchr(syntax->file.text.data + start, '/', token->span.start - start) != NULL;
        }
    }
    return false;
}
static void find_comment(Formatter *f) {
    const char *text = f->source->file.text.data;
    Gap *gap = &f->gap;
    while (gap->at < gap->end && text[gap->at] != '/') {
        if (text[gap->at] == '\n') {
            gap->lines++;
        }
        gap->at++;
    }
}
void fmt_reach(Formatter *f, const Token *at) {
    while (at->kind == T_NL) {
        at++;
    }
    f->next = at;
    f->gap = (Gap){.at = f->end, .end = at->span.start, .lines = f->end == 0 ? 1 : 0};
    find_comment(f);
}
bool fmt_commented(const Formatter *f) {
    return f->gap.at < f->gap.end;
}
bool fmt_blank_next(const Formatter *f) {
    return f->gap.lines > 1;
}
Text fmt_take_comment(Formatter *f) {
    assert(fmt_commented(f));
    const char *text = f->source->file.text.data;
    Gap *gap = &f->gap;
    const uint32_t start = gap->at;
    while (gap->at < gap->end && text[gap->at] != '\n') {
        gap->at++;
    }
    const Text result = fmt_trim_right((Text){text + start, gap->at - start});
    gap->lines = 0;
    find_comment(f);
    return result;
}
void fmt_emit(Formatter *f, OpKind kind) {
    fmt_push_op(&f->layout, (Op){.kind = kind});
}
void fmt_piece(Formatter *f, OpKind kind, Text text) {
    fmt_push_op(&f->layout, (Op){.kind = kind, .as.text = text});
}
void fmt_literal(Formatter *f, const char *text) {
    fmt_piece(f, WORD, (Text){text, strlen(text)});
}
void fmt_indent(Formatter *f, size_t levels) {
    fmt_push_op(&f->layout, (Op){.kind = INDENT, .as.levels = levels});
}
void fmt_dedent(Formatter *f, size_t levels) {
    fmt_push_op(&f->layout, (Op){.kind = DEDENT, .as.levels = levels});
}
void fmt_space(Formatter *f) {
    fmt_emit(f, SPACE);
}
void fmt_trailing(Formatter *f) {
    if (fmt_commented(f) && !f->gap.lines) {
        const Text text = fmt_take_comment(f);
        fmt_piece(f, TRAILING, text);
    }
}
void fmt_comments(Formatter *f) {
    fmt_trailing(f);
    while (fmt_commented(f)) {
        const Text text = fmt_take_comment(f);
        fmt_piece(f, COMMENT, text);
        fmt_emit(f, fmt_blank_next(f) ? EMPTY_LINE : HARD);
    }
}
void fmt_last_comments(Formatter *f) {
    fmt_trailing(f);
    while (fmt_commented(f)) {
        fmt_emit(f, fmt_blank_next(f) ? EMPTY_LINE : HARD);
        const Text text = fmt_take_comment(f);
        fmt_piece(f, COMMENT, text);
    }
}
void fmt_newline(Formatter *f) {
    fmt_trailing(f);
    if (f->substitution) {
        fmt_space(f);
    } else {
        fmt_emit(f, fmt_blank_next(f) ? EMPTY_LINE : HARD);
    }
}
void fmt_line(Formatter *f, OpKind kind) {
    assert(kind == SOFT || kind == PADDED);
    fmt_trailing(f);
    if (!f->substitution) {
        fmt_emit(f, kind);
    } else if (kind == PADDED) {
        fmt_space(f);
    }
}
void fmt_advance(Formatter *f) {
    assert(!fmt_commented(f));
    assert(f->next->kind != T_EOF);
    f->end = f->next->span.end;
    fmt_reach(f, f->next + 1);
}
void fmt_take_any(Formatter *f) {
    fmt_comments(f);
    const Text text = spelling(f->source, f->next);
    fmt_piece(f, WORD, text);
    fmt_advance(f);
}
void fmt_take_doc(Formatter *f) {
    fmt_comments(f);
    const Text source = spelling(f->source, f->next);
    const Text text = fmt_trim_right(source);
    fmt_piece(f, WORD, text);
    fmt_advance(f);
}
void fmt_take(Formatter *f, Kind kind) {
    assert(f->next->kind == kind);
    (void)kind;
    fmt_take_any(f);
}
void fmt_word(Formatter *f, Kind kind) {
    fmt_take(f, kind);
    fmt_space(f);
}
bool fmt_accept_token(Formatter *f, Kind kind) {
    if (f->next->kind != kind) {
        return false;
    }
    fmt_take_any(f);
    return true;
}
void fmt_eat_word(Formatter *f, Kind kind) {
    if (fmt_accept_token(f, kind)) {
        fmt_space(f);
    }
}
void fmt_binding_word(Formatter *f) {
    fmt_eat_word(f, T_LET);
    fmt_eat_word(f, T_MUT);
}
void fmt_skip_comma(Formatter *f) {
    if (f->next->kind == T_COMMA) {
        fmt_reach(f, f->next + 1);
    }
}
void fmt_comma(Formatter *f) {
    assert(f->next->kind == T_COMMA);
    fmt_literal(f, ",");
    fmt_skip_comma(f);
}
Mark fmt_begin_group(Formatter *f) {
    fmt_comments(f);
    return fmt_open_group(&f->layout, WHOLE);
}
void fmt_finish_group(Formatter *f, Mark mark, Mark tail) {
    fmt_close_group(&f->layout, mark, tail);
}
static void manifest(Formatter *f, const Node *entries) {
    for (const Node *entry = entries; entry; entry = entry->next) {
        if (entry != entries) {
            fmt_newline(f);
        }
        fmt_take_any(f);
        fmt_space(f);
        (void)fmt_assigned(f, T_EQ, required(entry, R_VALUE));
    }
}
FormatResult format_source(const Syntax *syntax, const Node *root, Buffer *out) {
    assert(!syntax->error_count);
    assert(!out->length);
    Formatter f = {.source = syntax, .layout = {.arena = syntax->arena}};
    f.capacity = root->height;
    f.links = (const Node **)NEW(syntax->arena, Node *, f.capacity);
    fmt_reach(&f, syntax->tokens);
    if (root->kind == N_FILE) {
        fmt_file_items(&f, root);
    } else {
        assert(root->kind == N_MANIFEST);
        manifest(&f, child(root, R_ENTRIES));
    }
    fmt_last_comments(&f);
    assert(f.next->kind == T_EOF);
    fmt_print_layout(&f.layout, out);
    return fmt_verify_format(syntax, root, (Text){out->data, out->length});
}
