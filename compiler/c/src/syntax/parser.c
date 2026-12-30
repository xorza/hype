#include "parser.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

Kind nth(const Parser *p, size_t n) {
    return p->at < p->limit && n < (size_t)(p->limit - p->at) ? p->at[n].kind : T_EOF;
}
Kind peek(const Parser *p) {
    return nth(p, 0);
}
const Token *bump(Parser *p) {
    const Token *at = p->at;
    if (at < p->limit) {
        ++p->at;
    }
    return at;
}
bool eat(Parser *p, Kind kind) {
    if (peek(p) != kind) {
        return false;
    }
    bump(p);
    return true;
}
static void syntax_problem(Parser *p, const Token *at, Problem issue) {
    if (p->abandoned || p->last_error == at || at >= p->sure_end || at->kind == T_INVALID) {
        return;
    }
    if (!p->last_error || p->last_error < at) {
        p->last_error = at;
    }
    issue.span = at->span;
    diagnose(p->s, issue);
}
void problem(Parser *p, const Token *at, SyntaxError error) {
    syntax_problem(p, at, (Problem){.error = error});
}
void expected(Parser *p, Expected what, Kind kind) {
    if (peek(p) == T_DOC) {
        problem(p, p->at, ERR_STRAY_DOC);
    } else {
        syntax_problem(
            p, p->at,
            (Problem){.error = ERR_EXPECTED, .expected = what, .want = kind, .found = peek(p)});
    }
}
bool expect(Parser *p, Kind kind) {
    if (eat(p, kind)) {
        return true;
    }
    expected(p, EXPECT_TOKEN, kind);
    return false;
}
const Token *name(Parser *p) {
    if (peek(p) == T_IDENT) {
        return bump(p);
    }
    expected(p, EXPECT_TOKEN, T_IDENT);
    return NULL;
}
bool at_word(const Parser *p, const char *word) {
    return peek(p) == T_IDENT && equals(spelling(p->s, p->at), word);
}
void newlines(Parser *p) {
    while (eat(p, T_NL)) {
    }
}

static void abandon(Parser *p, SyntaxError error) {
    p->sure_end = p->s->tokens + p->s->count;
    problem(p, p->at, error);
    p->abandoned = true;
    p->at = p->sure_end - 1;
}
bool enter(Parser *p) {
    if (p->depth == DEPTH_MAX) {
        abandon(p, ERR_TOO_DEEP);
        return false;
    }
    ++p->depth;
    return true;
}
// As `enter`, for the next link of a chain that is read from its last link outward.
bool enter_link(Parser *p) {
    if (p->links == HEIGHT_MAX) {
        abandon(p, ERR_TOO_LONG);
        return false;
    }
    ++p->links;
    return true;
}

bool touches_next(const Parser *p, size_t n) {
    return p->at[n].span.end == p->at[n + 1].span.start;
}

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

const Node *child(const Node *node, Role role) {
    for (size_t i = 0; i < node->count; i++) {
        const Field *const f = &node->fields[i];
        if (f->role == role) {
            assert(f->kind == CHILD || f->kind == LIST);
            return f->value.node;
        }
    }
    return NULL;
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

static bool is_postfix(NodeKind kind) {
    return kind == N_CALL || kind == N_INDEX || kind == N_GENERIC || kind == N_FIELD ||
           kind == N_TRY || kind == N_AWAIT;
}

// Whether a node of `kind` goes on from the child `of` as the next link of a chain: what stands to
// the left of an operator where that is one as tight, what a call, a field, an index or a `?` is of
// where it is another of these, or the `if` after an `else`.
static bool goes_on_from(NodeKind kind, const Field *fields, const Field *of) {
    const Node *const before = of->value.node;
    if (kind == N_BINARY) {
        return of->role == R_LHS && before->kind == N_BINARY &&
               same_power(fields[0].value.tag, tag_of(before, R_OP));
    }
    if (is_postfix(kind)) {
        return of->role != R_ARGS && of->role != R_INDEX && is_postfix(before->kind);
    }
    return kind == N_IF && of->role == R_OTHERWISE && before->kind == N_IF;
}

Node *finish(Parser *p, const Token *start, NodeKind kind, const Field *fields) {
    const Token *last = p->at > start ? p->at - 1 : start;
    unsigned height = 1, nested = 0;
    size_t count = 0;
    while (fields && count < FIELDS_MAX && fields[count].kind != END_FIELDS) {
        const Field *field = &fields[count++];
        if (field->kind != CHILD && field->kind != LIST) {
            continue;
        }
        for (const Node *n = field->value.node; n; n = n->next) {
            if (n->height >= height) {
                height = n->height + 1;
            }
            const unsigned levels = n->nested + !goes_on_from(kind, fields, field);
            nested = levels > nested ? levels : nested;
        }
    }
    const bool deep = nested >= DEPTH_MAX;
    if (kind == N_FILE || kind == N_HON) {
        nested = 0;
    } else if (deep || height > HEIGHT_MAX) {
        abandon(p, deep ? ERR_TOO_DEEP : ERR_TOO_LONG);
        kind = N_ERROR;
        height = 1;
        nested = 0;
        count = 0;
    }
    Node *node = arena_take(p->s->arena, 1, sizeof(Node) + count * sizeof(Field));
    *node = (Node){.kind = kind,
                   .height = (uint16_t)height,
                   .nested = (uint8_t)nested,
                   .count = (uint8_t)count,
                   .first = start,
                   .last = last};
    if (count) {
        memcpy(node->fields, fields, count * sizeof(Field));
    }
    return node;
}
Node *leaf(Parser *p, const Token *start, NodeKind kind) {
    return finish(p, start, kind, NULL);
}

void add(List *list, Node *node) {
    assert(node);
    assert(!node->next);
    if (list->tail) {
        list->tail->next = node;
    } else {
        list->head = node;
    }
    list->tail = node;
}

static bool statement_start(Kind k) {
    switch (k) {
    case T_LET:
    case T_DEFER:
    case T_FN:
    case T_STRUCT:
    case T_ENUM:
    case T_TRAIT:
    case T_EFFECT:
    case T_IMPL:
    case T_USE:
    case T_PUB:
    case T_EXPORT:
    case T_EXTERN:
    case T_AT:
        return true;
    default:
        return false;
    }
}
static void skip_string(Parser *p) {
    const bool block_text = peek(p) == T_BLOCK_START;
    size_t open = 0;
    do {
        const Kind k = peek(p);
        if (k == T_NL || k == T_EOF || (!block_text && (k == T_BLOCK_LINE || k == T_BLOCK_END))) {
            return;
        }
        if (k == T_BLOCK_LINE) {
            open = 1;
        }
        if (k == T_BLOCK_END) {
            open = 0;
        }
        if (k == T_STR_START || k == T_BLOCK_START || k == T_OPEN) {
            open++;
        }
        if (k == T_STR_END || k == T_CLOSE) {
            --open;
        }
        bump(p);
    } while (open);
}
void recover(Parser *p, Recovery mode, Kind close) {
    size_t depth = 0;
    for (;;) {
        const Kind k = peek(p);
        if (k == T_EOF || k == T_BLOCK_LINE || k == T_BLOCK_END || k == T_CLOSE || k == T_STR_END) {
            return;
        }
        if (!depth && (k == T_NL || k == close || (mode == SKIP_STATEMENT && statement_start(k)) ||
                       (mode == SKIP_BRACE && k == T_COMMA) ||
                       (mode == SKIP_COMMA && (k == T_COMMA || k == T_LC)))) {
            return;
        }
        if (k == T_STR_START || k == T_BLOCK_START) {
            skip_string(p);
            continue;
        }
        if (k == T_LP || k == T_LB || k == T_LC) {
            ++depth;
        }
        if (k == T_RP || k == T_RB || k == T_RC) {
            if (!depth) {
                return;
            }
            --depth;
        }
        bump(p);
    }
}
Node *error_line(Parser *p, const Token *start) {
    recover(p, SKIP_LINE, T_EOF);
    return leaf(p, start, N_ERROR);
}
static void progress(Parser *p, const Token *before) {
    if (p->at == before) {
        expected(p, EXPECT_LINE_END, T_NL);
        bump(p);
    }
}
void end_line(Parser *p, const Token *before) {
    const Kind k = peek(p);
    if (p->at != p->cut_at && k != T_NL && k != T_RC && k != T_EOF) {
        expected(p, EXPECT_LINE_END, T_NL);
        recover(p, SKIP_STATEMENT, T_EOF);
    }
    progress(p, before);
}
Node *docs(Parser *p, Kind kind) {
    List list = {0};
    while (peek(p) == kind) {
        const Token *at = bump(p);
        add(&list, leaf(p, at, N_DOC));
    }
    return list.head;
}
void stray(Parser *p, const Node *doc) {
    if (doc) {
        problem(p, doc->first, ERR_STRAY_DOC);
    }
}
static bool last_entry(const Parser *p) {
    size_t n = 0;
    while (nth(p, n) == T_NL || nth(p, n) == T_DOC) {
        ++n;
    }
    return nth(p, n) == T_RC || nth(p, n) == T_EOF;
}
bool at_entry(Parser *p) {
    newlines(p);
    if (last_entry(p)) {
        stray(p, docs(p, T_DOC));
    }
    return peek(p) != T_RC && peek(p) != T_EOF;
}
static bool ends_block(const Node *node) {
    if (!node || node->kind != N_COMPTIME) {
        return false;
    }
    const Node *const inner = required(node, R_INNER);
    if (inner->kind != N_IF && inner->kind != N_FOR) {
        return false;
    }
    const Node *const body = required(inner, inner->kind == N_IF ? R_THEN : R_BODY);
    return body->kind == N_MEMBERS || body->kind == N_FIELDS || body->kind == N_ARMS;
}

Node *sequence(Parser *p, Delimiter mode, Kind close, ParseOne one, Items of) {
    List list = {0};
    const Reads around = p->reads;
    p->reads = of.reads;
    while (mode == BRACE_LIST ? at_entry(p) : (peek(p) != close && peek(p) != T_EOF)) {
        const Token *before = p->at;
        if (of.variadic && peek(p) == T_ELLIPSIS) {
            if (nth(p, 1) == close || (nth(p, 1) == T_COMMA && nth(p, 2) == close)) {
                *of.variadic = before;
            } else {
                problem(p, before, ERR_VARIADIC_NOT_LAST);
            }
            bump(p);
        } else {
            add(&list, one(p));
        }
        if (mode == BRACE_LIST) {
            if (!eat(p, T_COMMA) && !ends_block(list.tail) && !last_entry(p)) {
                if (peek(p) == T_FAT_ARROW && list.tail && list.tail->kind == N_ARM) {
                    problem(p, p->at, ERR_ARM_GOES_ON);
                } else {
                    expected(p, EXPECT_COMMA_OR, close);
                }
                recover(p, SKIP_BRACE, close);
                eat(p, T_COMMA);
            }
            progress(p, before);
        } else if (!eat(p, T_COMMA)) {
            if (ends_block(list.tail) && p->at > before) {
                newlines(p);
                continue;
            }
            if (peek(p) != close) {
                expected(p, EXPECT_COMMA_OR, close);
                recover(p, SKIP_COMMA, close);
                if (eat(p, T_COMMA)) {
                    continue;
                }
            }
            break;
        }
    }
    p->reads = around;
    expect(p, close);
    return list.head;
}
Node *commas(Parser *p, Kind close, ParseOne one) {
    return sequence(p, COMMA_LIST, close, one, (Items){.reads = READS_VALUE});
}
// A list of types in `< >`, or nothing. One in `[ ]` is reported and read too.
Node *type_list(Parser *p, ParseOne one) {
    const Kind open = peek(p);
    if (open != T_LT && open != T_LB) {
        return NULL;
    }
    if (open == T_LB) {
        problem(p, p->at, ERR_TYPES_IN_BRACKETS);
    } else if (nth(p, 1) == T_GT) {
        problem(p, p->at, ERR_EMPTY_TYPES);
    }
    bump(p);
    return sequence(p, COMMA_LIST, open == T_LB ? T_RB : T_GT, one, (Items){.reads = READS_TYPE});
}
Node *braces(Parser *p, ParseOne one) {
    return expect(p, T_LC) ? sequence(p, BRACE_LIST, T_RC, one, (Items){.reads = READS_VALUE})
                           : NULL;
}

// One value to the end of the file. Past an error nothing is said of what follows it.
static Node *hon(Parser *p) {
    newlines(p);
    const size_t problem_count = p->s->problem_count;
    Node *value = expression(p);
    newlines(p);
    if (peek(p) != T_EOF) {
        if (p->s->problem_count == problem_count) {
            expected(p, EXPECT_FILE_END, T_EOF);
        }
        p->at = p->limit;
    }
    return MAKE(p, p->s->tokens, HON, CHILD_OF(VALUE, value));
}

Node *parse(Syntax *s, Grammar grammar) {
    if (!s->tokens) {
        lex(s);
    }
    const Token *end = s->tokens + s->count;
    Parser state = {.s = s, .at = s->tokens, .limit = end - 1, .sure_end = end};
    Parser *p = &state;
    if (grammar == HON) {
        return hon(p);
    }
    find_unclosed(p);
    Node *doc = docs(p, T_MODULE_DOC);
    Node *when = module_when(p);
    List items = {0};
    for (;;) {
        while (at_entry(p)) {
            const Token *before = p->at;
            add(&items, item(p));
            end_line(p, before);
        }
        if (peek(p) == T_EOF) {
            break;
        }
        expected(p, EXPECT_ITEM, T_EOF);
        bump(p);
    }
    return MAKE(p, s->tokens, FILE, LIST_OF(DOCS, doc), CHILD_OF(WHEN, when),
                LIST_OF(ITEMS, items.head));
}
