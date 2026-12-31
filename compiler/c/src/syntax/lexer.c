#include "lexer.h"
#include "base/arena.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax_error.h"
#include "token.h"
#include <string.h>

enum { PAGE_TOKENS = 512 };
typedef struct TokenPage TokenPage;
struct TokenPage {
    TokenPage *previous;
    Token tokens[PAGE_TOKENS];
};

typedef struct Quote Quote;
struct Quote {
    Quote *outer;
    size_t start, close, close_line, model, indent, subst, braces, groups;
    bool in_expression;
};
typedef struct {
    Syntax *syntax;
    Arena scratch;
    TokenPage *page;
    size_t count;
    Text text;
    size_t pos;
    Quote *quote;
    uint32_t character;
} Lexer;

static char byte(const Lexer *l, size_t at) {
    return at < l->text.length ? l->text.data[at] : 0;
}
static char current(const Lexer *l) {
    return byte(l, l->pos);
}
static bool pair(const Lexer *l, char a, char b) {
    return current(l) == a && byte(l, l->pos + 1) == b;
}
static void error(const Lexer *l, SyntaxError kind, size_t start, size_t end) {
    // What is read again was told of the first time.
    if (l->syntax) {
        diagnose(l->syntax, (Problem){.span = {.start = (uint32_t)start, .end = (uint32_t)end},
                                      .text = syntax_error(l->syntax, kind, start)});
    }
}
static void emit(Lexer *l, Kind kind, size_t start, size_t end) {
    const size_t at = l->count++ % PAGE_TOKENS;
    if (!at) {
        TokenPage *page = NEW(&l->scratch, TokenPage, 1);
        page->previous = l->page;
        l->page = page;
    }
    const uint32_t scalar = kind == T_CHAR ? l->character : 0;
    l->page->tokens[at] =
        (Token){.kind = (uint8_t)kind,
                .character = {(uint8_t)scalar, (uint8_t)(scalar >> 8U), (uint8_t)(scalar >> 16U)},
                .span = {.start = (uint32_t)start, .end = (uint32_t)end}};
}

// The parser keeps pointers into one contiguous array. Only the tokens emitted
// need to stay live, even for a file of mostly comments or a long literal.
static void finish(Lexer *l) {
    Syntax *s = l->syntax;
    s->count = l->count;
    s->tokens = NEW(s->arena, Token, s->count);
    size_t end = s->count;
    for (const TokenPage *page = l->page; page; page = page->previous) {
        const size_t start = (end - 1) / PAGE_TOKENS * PAGE_TOKENS;
        memcpy(&s->tokens[start], page->tokens, (end - start) * sizeof(Token));
        end = start;
    }
    arena_clear(&l->scratch);
}
static bool digit(char c) {
    return c >= '0' && c <= '9';
}
static bool alpha(char c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}
static bool word(char c) {
    return alpha(c) || digit(c) || c == '_';
}
static unsigned hex(char c) {
    if (digit(c)) {
        return (unsigned)(c - '0');
    }
    if (c >= 'a' && c <= 'f') {
        return (unsigned)(c - 'a') + 10;
    }
    if (c >= 'A' && c <= 'F') {
        return (unsigned)(c - 'A') + 10;
    }
    return 16;
}
static bool line_end(const Lexer *l) {
    return l->pos == l->text.length || current(l) == '\n' || current(l) == '\r';
}
static size_t line_break(const Lexer *l, size_t at) {
    while (at < l->text.length && byte(l, at) != '\n') {
        ++at;
    }
    return at;
}
static size_t trim_cr(const Lexer *l, size_t end) {
    return end && end < l->text.length && byte(l, end - 1) == '\r' ? end - 1 : end;
}
static size_t line_stop(const Lexer *l, size_t at) {
    return trim_cr(l, line_break(l, at));
}
static size_t spaces(const Lexer *l, size_t at) {
    while (byte(l, at) == ' ' || byte(l, at) == '\t') {
        at++;
    }
    return at;
}

static uint32_t escape(Lexer *l) {
    const size_t start = l->pos++;
    if (line_end(l)) {
        error(l, ERR_UNKNOWN_ESCAPE, start, l->pos);
        return 0;
    }
    const uint32_t c = scalar(l->text.data, &l->pos);
    if (c != 'u' && c != 'x') {
        if (!c || c > 127 || !strchr("nrt0\\\"'$", (int)c)) {
            error(l, ERR_UNKNOWN_ESCAPE, start, l->pos);
        }
        switch (c) {
        case '0':
            return 0;
        case 'r':
            return '\r';
        case 't':
            return '\t';
        case 'n':
            return '\n';
        default:
            return c;
        }
    }
    if (c == 'u') {
        if (current(l) != '{') {
            error(l, ERR_INVALID_ESCAPE, start, l->pos);
            return 0;
        }
        l->pos++;
    }
    const size_t digits = l->pos;
    unsigned value = 0;
    while (l->pos - digits < (c == 'x' ? 2U : 6U) && hex(current(l)) < 16) {
        value = value * 16 + hex(current(l));
        ++l->pos;
    }
    const size_t n = l->pos - digits;
    if (c == 'x') {
        if (n != 2 || value > 127) {
            error(l, ERR_INVALID_ESCAPE, start, l->pos);
        }
    } else {
        const bool close = current(l) == '}';
        if (close) {
            ++l->pos;
        }
        if (!close || !n || value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff)) {
            error(l, ERR_INVALID_ESCAPE, start, l->pos);
        }
    }
    return value;
}

void decode_piece(Syntax *s, const Token *token, Buffer *out) {
    Lexer l = {.text = spelling(s, token)};
    while (l.pos < l.text.length) {
        const size_t start = l.pos;
        while (l.pos < l.text.length && current(&l) != '\\') {
            ++l.pos;
        }
        append(out, (Text){.data = l.text.data + start, .length = l.pos - start});
        if (l.pos < l.text.length) {
            write_scalar(out, escape(&l));
        }
    }
}

static Kind character(Lexer *l) {
    const size_t start = l->pos++;
    size_t count = 0;
    while (!line_end(l) && current(l) != '\'') {
        if (current(l) == '\\') {
            l->character = escape(l);
        } else {
            l->character = scalar(l->text.data, &l->pos);
        }
        ++count;
    }
    if (line_end(l)) {
        error(l, ERR_UNTERMINATED_CHAR, start, l->pos);
    } else {
        ++l->pos;
        if (count != 1) {
            error(l, ERR_NOT_ONE_CHAR, start, l->pos);
        }
    }
    return T_CHAR;
}

bool int_suffix(Text suffix) {
    if (equals(suffix, "isize") || equals(suffix, "usize")) {
        return true;
    }
    if (suffix.length < 2 || suffix.length > 3 ||
        (suffix.data[0] != 'i' && suffix.data[0] != 'u') || suffix.data[1] == '0') {
        return false;
    }
    unsigned bits = 0;
    for (size_t i = 1; i < suffix.length; i++) {
        if (!digit(suffix.data[i])) {
            return false;
        }
        bits = bits * 10 + hex(suffix.data[i]);
    }
    return bits <= 64;
}

// Whether an `e` that digits follow is at `at`.
static bool exponent_at(const Lexer *l, size_t at) {
    if (byte(l, at) != 'e' && byte(l, at) != 'E') {
        return false;
    }
    const char sign = byte(l, at + 1);
    return digit(byte(l, at + (sign == '+' || sign == '-' ? 2 : 1)));
}

static Kind number(Lexer *l) {
    const size_t start = l->pos;
    unsigned base = 10;
    if (pair(l, '0', 'x')) {
        base = 16;
    }
    if (pair(l, '0', 'b')) {
        base = 2;
    }
    if (pair(l, '0', 'o')) {
        base = 8;
    }
    if (base != 10) {
        l->pos += 2;
    }
    bool any = false;
    size_t exponent = SIZE_MAX, whole_end = start;
    Kind kind = T_INT;
    size_t bad = SIZE_MAX;
    for (;;) {
        const size_t from = l->pos;
        while (hex(current(l)) < base || current(l) == '_') {
            if (current(l) != '_') {
                any = true;
            } else if (bad == SIZE_MAX &&
                       (l->pos == from || byte(l, l->pos + 1) == '_' ||
                        (hex(byte(l, l->pos + 1)) >= base && !alpha(byte(l, l->pos + 1))) ||
                        (base == 10 && exponent == SIZE_MAX && exponent_at(l, l->pos + 1)))) {
                bad = l->pos;
            }
            ++l->pos;
        }
        if (from == start) {
            whole_end = l->pos;
        }
        if (base != 10 || exponent != SIZE_MAX) {
            break;
        }
        if (kind == T_INT && current(l) == '.' && digit(byte(l, l->pos + 1))) {
            ++l->pos;
        } else if (exponent_at(l, l->pos)) {
            exponent = l->pos;
            l->pos += digit(byte(l, l->pos + 1)) ? 1 : 2;
        } else {
            break;
        }
        kind = T_FLOAT;
    }
    const size_t rest = l->pos;
    while (word(current(l))) {
        ++l->pos;
    }
    if (!any) {
        error(l, ERR_NO_DIGITS, start, l->pos);
    } else if (bad != SIZE_MAX) {
        error(l, ERR_MISPLACED_UNDERSCORE, bad, bad + 1);
    } else if (base == 10 && byte(l, start) == '0' &&
               whole_end > start + (byte(l, start + 1) == '_' ? 2U : 1U)) {
        error(l, ERR_LEADING_ZERO, start, whole_end);
    } else if (exponent != SIZE_MAX && (byte(l, exponent) == 'E' || byte(l, exponent + 1) == '+')) {
        error(l, ERR_EXPONENT_FORM, exponent, rest);
    } else if (rest != l->pos) {
        const Text suffix = {.data = l->text.data + rest, .length = l->pos - rest};
        if (!alpha(byte(l, rest))) {
            error(l, ERR_INVALID_DIGIT, rest, rest + 1);
        } else if (byte(l, rest - 1) != '_') {
            error(l, ERR_SUFFIX_WITHOUT_UNDERSCORE, rest, l->pos);
        } else if (int_suffix(suffix)) {
            if (kind == T_FLOAT) {
                error(l, ERR_INT_SUFFIX_ON_FLOAT, rest, l->pos);
            }
        } else if (equals(suffix, "f16") || equals(suffix, "f32") || equals(suffix, "f64")) {
            if (base != 10) {
                error(l, ERR_FLOAT_SUFFIX_ON_PREFIXED, rest, l->pos);
            }
        } else {
            error(l, ERR_UNKNOWN_SUFFIX, rest, l->pos);
        }
    }
    return kind;
}

static size_t quotes(const Lexer *l, size_t at) {
    const size_t start = at;
    while (byte(l, at) == '"') {
        ++at;
    }
    return at - start;
}

static bool blank(const Lexer *l, size_t at) {
    return at == l->text.length || byte(l, at) == '\n' ||
           (byte(l, at) == '\r' && byte(l, at + 1) == '\n');
}
static void settle(Lexer *l) {
    const Quote *q = l->quote;
    if (l->pos < q->close_line &&
        (l->pos + 1 == q->close_line || (l->pos + 2 == q->close_line && pair(l, '\r', '\n')))) {
        l->pos = q->close;
    }
}

static void block_line(Lexer *l, size_t start) {
    const Quote *q = l->quote;
    const size_t space = spaces(l, start) - start;
    l->pos = start + (space < q->indent ? space : q->indent);
    settle(l);
    if (l->pos != q->close && !blank(l, l->pos) &&
        memcmp(l->text.data + start, l->text.data + q->model, q->indent) != 0) {
        error(l, ERR_BLOCK_INDENT, l->pos, line_stop(l, l->pos));
    }
}
static void triple(Lexer *l, size_t after) {
    const size_t start = l->pos;
    // In a substitution on its line alone: further on would be past the string around it.
    const size_t limit =
        !l->quote && blank(l, spaces(l, after)) ? l->text.length : line_break(l, after);
    l->pos = after;
    for (size_t i = after; i < limit;) {
        const size_t count = quotes(l, i);
        if (count >= 3) {
            l->pos = i + count;
            break;
        }
        i += count ? count : 1;
    }
    error(l, ERR_TRIPLE_QUOTES, start, start + 3);
    emit(l, T_INVALID, start, l->pos);
}
static bool begin_string(Lexer *l) {
    const size_t start = l->pos;
    const size_t count = quotes(l, start);
    if (count >= 3) {
        triple(l, start + count);
        return false;
    }
    Quote *q = NEW(&l->scratch, Quote, 1);
    *q = (Quote){.outer = l->quote, .start = start, .indent = SIZE_MAX};
    l->quote = q;
    ++l->pos;
    if (q->outer || !blank(l, spaces(l, l->pos))) {
        emit(l, T_STR_START, start, l->pos);
        return false;
    }
    emit(l, T_BLOCK_START, start, l->pos);
    size_t line = start;
    while (line && byte(l, line - 1) != '\n') {
        --line;
    }
    const size_t margin = spaces(l, line) - line;
    const size_t first = line_break(l, start) + 1;
    size_t next = l->text.length;
    for (size_t at = first; at < l->text.length; at = line_break(l, at) + 1) {
        const size_t content = spaces(l, at);
        if (blank(l, content)) {
            continue;
        }
        const size_t width = content - at;
        if (width <= margin) {
            if (byte(l, content) != '"') {
                next = at - 1;
                break;
            }
            if (width != margin || memcmp(l->text.data + line, l->text.data + at, margin) != 0) {
                error(l, ERR_UNTERMINATED_BLOCK, start, start + 1);
            }
            q->close = content;
            q->close_line = at;
            block_line(l, first);
            return false;
        }
        if (q->indent == SIZE_MAX) {
            q->model = at;
        }
        if (width < q->indent) {
            q->indent = width;
        }
    }
    error(l, ERR_UNTERMINATED_BLOCK, start, start + 1);
    l->quote = NULL;
    l->pos = next;
    return true;
}
static void piece(Lexer *l) {
    Quote *q = l->quote;
    const size_t start = l->pos;
    if (q->close ? start == q->close : current(l) == '"') {
        ++l->pos;
        emit(l, q->close ? T_BLOCK_END : T_STR_END, start, l->pos);
        l->quote = q->outer;
    } else if (pair(l, '$', '{')) {
        q->in_expression = true;
        q->subst = start;
        q->braces = 0;
        q->groups = 0;
        l->pos += 2;
        emit(l, T_OPEN, start, l->pos);
    } else if (q->close && blank(l, l->pos)) {
        const size_t end = start + (current(l) == '\n' ? 1U : 2U);
        emit(l, T_BLOCK_LINE, start, end);
        block_line(l, end);
    } else {
        while (!pair(l, '$', '{') &&
               (q->close ? !blank(l, l->pos) : !line_end(l) && current(l) != '"')) {
            if (current(l) == '\\') {
                (void)escape(l);
            } else {
                ++l->pos;
            }
        }
        emit(l, q->close ? T_BLOCK_TEXT : T_STR_TEXT, start, l->pos);
        if (q->close) {
            settle(l);
        }
    }
}

static Kind doc(const Lexer *l) {
    if (!pair(l, '/', '/')) {
        return T_INVALID;
    }
    if (byte(l, l->pos + 2) == '!') {
        return T_MODULE_DOC;
    }
    if (byte(l, l->pos + 2) == '/' && byte(l, l->pos + 3) != '/') {
        return T_DOC;
    }
    return T_INVALID;
}

static bool trivia(Lexer *l) {
    const char c = current(l);
    if (c == ' ' || c == '\t' || c == '\r' || c == '\n') {
        l->pos++;
        return true;
    }
    if (pair(l, '/', '/') && doc(l) == T_INVALID) {
        l->pos = line_stop(l, l->pos);
        return true;
    }
    size_t after = l->pos;
    if (!hidden(scalar(l->text.data, &after))) {
        return false;
    }
    l->pos = after;
    return true;
}

bool ends_statement(Kind k) {
    switch (k) {
    case T_IDENT:
    case T_BLANK:
    case T_INT:
    case T_FLOAT:
    case T_CHAR:
    case T_STR_END:
    case T_BLOCK_END:
    case T_TRUE:
    case T_FALSE:
    case T_RP:
    case T_RB:
    case T_RC:
    case T_QUESTION:
    case T_BREAK:
    case T_CONTINUE:
    case T_RETURN:
    case T_STATIC:
    // It may close a list of types.
    case T_GT:
        return true;
    default:
        return false;
    }
}

static bool continues(const Lexer *l) {
    return current(l) == '.' || current(l) == ')' || current(l) == ']' || current(l) == '>';
}

static Kind code(Lexer *l) {
    const size_t start = l->pos;
    if (digit(current(l))) {
        return number(l);
    }
    if (word(current(l))) {
        while (word(current(l))) {
            ++l->pos;
        }
        return keyword((Text){.data = l->text.data + start, .length = l->pos - start});
    }
    if (current(l) == '\'') {
        return character(l);
    }
    size_t n = 0;
    const Kind k =
        punctuation((Text){.data = l->text.data + start, .length = l->text.length - start}, &n);
    l->pos += n;
    if (k == T_INVALID) {
        while (l->pos < l->text.length && !word(current(l)) &&
               (!current(l) || !strchr(" \t\r\n'\"()[]{},:@?.=!<>+-*/%&|^", current(l)))) {
            ++l->pos;
        }
        error(l, ERR_INVALID_CHARACTER, start, l->pos);
    }
    return k;
}

static void substitution(Lexer *l) {
    Quote *q = l->quote;
    const size_t start = l->pos;
    // Whatever else is open.
    if (!q->braces && current(l) == '}') {
        ++l->pos;
        emit(l, T_CLOSE, start, l->pos);
        q->in_expression = false;
        if (q->close) {
            settle(l);
        }
    } else if (!q->braces && !q->groups && current(l) == ':') {
        while (!line_end(l) && current(l) != '}' && current(l) != '"') {
            ++l->pos;
        }
        emit(l, T_FORMAT, start, l->pos);
    } else {
        const Kind k = code(l);
        if (k == T_LC) {
            ++q->braces;
        } else if (k == T_RC) {
            --q->braces;
        } else if (k == T_LP || k == T_LB) {
            ++q->groups;
        } else if (q->groups && (k == T_RP || k == T_RB)) {
            --q->groups;
        }
        emit(l, k, start, l->pos);
    }
}

void lex(Syntax *s) {
    Lexer lexer = {.syntax = s, .text = s->file.text, .scratch = {.memory = s->arena->memory}};
    Lexer *const l = &lexer;
    const size_t length = l->text.length;
    for (size_t i = 0; i < length;) {
        const size_t start = i;
        const uint32_t c = scalar(l->text.data, &i);
        if (c != '\t' && c != '\n' && !(c == '\r' && byte(l, i) == '\n') && hidden(c)) {
            error(l, !start && c == 0xfeff ? ERR_BYTE_ORDER_MARK : ERR_HIDDEN, start, i);
        }
    }
    bool cut = false;
    size_t line = 0;
    for (;;) {
        if (l->quote && !l->quote->in_expression) {
            if (l->quote->close || !line_end(l)) {
                piece(l);
                continue;
            }
            cut = true;
        }
        size_t nl = SIZE_MAX;
        if (!cut || !l->quote) {
            while (l->pos < length) {
                if (current(l) == '\n') {
                    if (nl == SIZE_MAX) {
                        nl = l->pos;
                    }
                    line = l->pos + 1;
                }
                if (!trivia(l)) {
                    break;
                }
            }
        }
        if (l->quote && (cut || nl != SIZE_MAX || l->pos == length)) {
            while (l->quote->outer) {
                l->quote = l->quote->outer;
            }
            const size_t end = nl == SIZE_MAX ? l->pos : nl;
            if (l->quote->close) {
                l->pos = trim_cr(l, end);
                error(l, ERR_UNTERMINATED_SUBST, l->quote->subst, l->pos);
                l->quote->in_expression = false;
                settle(l);
                cut = false;
                continue;
            }
            error(l, ERR_UNTERMINATED_STRING, l->quote->start, end);
            l->quote = NULL;
            if (cut) {
                continue;
            }
            cut = true;
        }
        const Kind last = l->page ? l->page->tokens[(l->count - 1) % PAGE_TOKENS].kind : T_EOF;
        if (nl != SIZE_MAX && (cut || (ends_statement(last) && !continues(l)))) {
            emit(l, T_NL, nl, nl + 1);
        }
        cut = false;
        if (l->pos == length) {
            emit(l, T_EOF, length, length);
            finish(l);
            return;
        }
        const size_t start = l->pos;
        const Kind documentation = doc(l);
        if (documentation != T_INVALID) {
            bool first = true;
            for (size_t i = line; i < start;) {
                const uint32_t c = scalar(l->text.data, &i);
                if (c != ' ' && !hidden(c)) {
                    first = false;
                    break;
                }
            }
            l->pos = line_stop(l, start);
            if (!first) {
                error(l, ERR_DOC_AFTER_CODE, start, l->pos);
            } else if (documentation == T_MODULE_DOC && last != T_EOF && last != T_MODULE_DOC) {
                error(l, ERR_MODULE_DOC_BELOW, start, l->pos);
            } else {
                emit(l, documentation, start, l->pos);
            }
        } else if (current(l) == '"') {
            cut = begin_string(l);
        } else if (l->quote) {
            substitution(l);
        } else {
            const Kind k = code(l);
            emit(l, k, start, l->pos);
        }
    }
}
