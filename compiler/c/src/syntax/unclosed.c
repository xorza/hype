#include "unclosed.h"
#include "base/arena.h"
#include "item.h"
#include "parser.h"
#include "token.h"

typedef struct {
    const Token *at;
    size_t column;
} Brace;
typedef struct {
    const Token *start, *end;
    size_t column, outer;
    bool attributes;
} Open;
typedef struct {
    Parser *parser;
    Open *items;
    size_t count;
    Brace braces[DEPTH_MAX];
    size_t depth;
} Scan;

static Cut *cut_of(const Scan *scan, const Open *item) {
    return &scan->parser->cuts[item->start - scan->parser->s->tokens];
}
static Open *top(const Scan *scan) {
    return scan->count ? &scan->items[scan->count - 1] : NULL;
}
static void lose(Scan *scan) {
    const Token *at = scan->braces[--scan->depth].at;
    if (!scan->count) {
        return;
    }
    Cut *cut = cut_of(scan, top(scan));
    Lost *lost = NEW(scan->parser->s->arena, Lost, 1);
    *lost = (Lost){.brace = at, .next = cut->lost};
    cut->lost = lost;
}
static void end_item(Scan *scan, const Token *end) {
    const Open *item = &scan->items[scan->count - 1];
    while (scan->depth > item->outer) {
        lose(scan);
    }
    cut_of(scan, item)->end = item->end ? item->end : end;
    scan->count--;
}
static void start_item(Scan *scan, size_t column, const Token *docs_start) {
    const Token *at = scan->parser->at;
    const bool attributes = at->kind == T_AT;
    Open *last = top(scan);
    if (last && last->attributes && last->column == column && last->outer == scan->depth) {
        last->attributes = attributes;
        return;
    }
    while (scan->count && top(scan)->column >= column) {
        end_item(scan, docs_start ? docs_start : at);
    }
    scan->items[scan->count++] = (Open){
        .start = at, .end = NULL, .column = column, .outer = scan->depth, .attributes = attributes};
}
static void close_brace(Scan *scan, size_t column) {
    size_t closed = scan->depth - 1;
    for (size_t i = scan->depth; i > 0; i--) {
        if (scan->braces[i - 1].column == column) {
            closed = i - 1;
            break;
        }
    }
    for (;;) {
        while (scan->count && top(scan)->outer >= scan->depth) {
            end_item(scan, scan->parser->at);
        }
        if (scan->depth == closed + 1) {
            break;
        }
        lose(scan);
    }
    scan->depth--;
    Open *item = top(scan);
    if (item && item->outer == closed) {
        item->end = scan->parser->at + 1;
    }
}

// Whether what follows a token of `kind` is in the braces of a name that is put together, which are
// on one line and none that a body has.
static bool stays_in_name(bool in_name, Kind kind) {
    return kind == T_NAME_OPEN || (in_name && kind != T_RC && kind != T_NL);
}

void find_unclosed(Parser *p) {
    const Syntax *s = p->s;
    size_t opens = 0, closes = 0;
    bool in_name = false;
    for (size_t i = 0; i < s->count; i++) {
        const Kind k = (Kind)s->tokens[i].kind;
        if (k == T_LC) {
            opens++;
        }
        if (k == T_RC && !in_name) {
            closes++;
        }
        in_name = stays_in_name(in_name, k);
    }
    if (opens <= closes) {
        return;
    }
    p->cuts = NEW(s->arena, Cut, s->count);
    for (size_t i = 0; i < s->count; i++) {
        p->cuts[i] = (Cut){0};
    }
    Scan scan = {.parser = p, .items = NEW(s->arena, Open, s->count)};
    size_t read = 0, line = 0, column = 0;
    const Token *doc = NULL;
    in_name = false;
    for (; p->at < p->limit; p->at++) {
        const size_t start = p->at->span.start;
        bool first = p->at == s->tokens;
        while (read < start) {
            if (s->file.text.data[read++] == '\n') {
                first = true;
                line = read;
            }
        }
        if (first) {
            column = start - line;
            if (at_item(p) || (at_constant(p) && (!scan.count || column <= top(&scan)->column))) {
                start_item(&scan, column, doc);
            }
        }
        const Kind k = peek(p);
        if (k == T_DOC) {
            if (!doc) {
                doc = p->at;
            }
        } else if (k != T_NL) {
            doc = NULL;
        }
        if (k == T_LC) {
            if (scan.depth == DEPTH_MAX) {
                p->cuts = NULL;
                p->at = s->tokens;
                return;
            }
            Open *last = top(&scan);
            size_t indent = column;
            if (last && last->outer == scan.depth) {
                indent = last->column;
                last->end = NULL;
            }
            scan.braces[scan.depth++] = (Brace){.at = p->at, .column = indent};
        } else if (k == T_RC && !in_name && scan.depth) {
            close_brace(&scan, first ? column : SIZE_MAX);
        }
        in_name = stays_in_name(in_name, k);
    }
    while (scan.count) {
        end_item(&scan, p->limit);
    }
    p->at = s->tokens;
}
