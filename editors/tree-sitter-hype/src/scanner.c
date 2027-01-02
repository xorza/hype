// The tokens the compiler tells apart by looking further than one token ahead.
//
// A line end closes a statement. The compiler's lexer emits one after a token that can end a
// statement, unless the next line starts with `.`, `)`, `]` or `>`. Here the parser says
// whether a statement may end, which is the same question for a text the compiler accepts.
//
// A `<` after a name opens a list of types in a type, and in a value where a `>` closes one and no operand
// follows (`TypeLists` of the compiler's parser). A `{` there opens the effects of a call where a `(` follows its
// `}` (`Parser.at_effects`).
//
// A block is a text of several lines, from a quote that ends its line to one that starts a line as far
// in (`Block` of the compiler's lexer). So every line end is a token of this scanner, which keeps how
// far in the line after it starts. The quote that opens a block reads on to the one that closes it for
// the white space its lines share, and what it found is the scanner's state until the block ends.

#include <string.h>

#include "tree_sitter/alloc.h"
#include "tree_sitter/parser.h"

enum TokenType {
    NEWLINE,
    BLOCK_START,
    BLOCK_TEXT,
    BLOCK_LINE,
    BLOCK_ESCAPE,
    BLOCK_SUBST,
    BLOCK_END,
    // A line end that closes nothing, which may stand anywhere.
    LINE_BREAK,
    TYPES_OPEN,
    LESS,
    EFFECTS_OPEN,
    NAME_START,
    NAME_REST,
};

typedef struct {
    // The blanks the line starts with that the scanner is on.
    uint32_t margin;
    // The blanks the lines of the block share that it is in.
    uint32_t indent;
    // The lines of text still to end, the current one counted.
    uint32_t lines;
    bool is_in_block;
    // Whether the line end after the opening quote is still to pass.
    bool is_opening;
    // Whether the white space a line loses is still to pass.
    bool is_at_line_start;
} Scanner;

void *tree_sitter_hype_external_scanner_create(void) {
    return ts_calloc(1, sizeof(Scanner));
}

void tree_sitter_hype_external_scanner_destroy(void *payload) {
    ts_free(payload);
}

unsigned tree_sitter_hype_external_scanner_serialize(void *payload, char *buffer) {
    memcpy(buffer, payload, sizeof(Scanner));
    return sizeof(Scanner);
}

void tree_sitter_hype_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
    memset(payload, 0, sizeof(Scanner));
    if (length == sizeof(Scanner)) {
        memcpy(payload, buffer, length);
    }
}

static bool is_blank(int32_t c) {
    return c == ' ' || c == '\t' || c == '\r';
}

static bool is_word_part(int32_t c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_';
}

// A word that a `${` touches: a part of a name that is put together.
static bool scan_name_start(TSLexer *lexer) {
    while (is_word_part(lexer->lookahead)) {
        lexer->advance(lexer, false);
    }
    lexer->mark_end(lexer);
    lexer->result_symbol = NAME_START;
    if (lexer->lookahead != '$') {
        return false;
    }
    lexer->advance(lexer, false);
    return lexer->lookahead == '{';
}

// Passes blanks, line ends and comments. False where it stops after a lone `/`, which it has
// taken: the caller's next character is then not the first of a token.
static bool skip_trivia(TSLexer *lexer) {
    for (;;) {
        while (is_blank(lexer->lookahead) || lexer->lookahead == '\n') {
            lexer->advance(lexer, false);
        }
        if (lexer->lookahead != '/') {
            return true;
        }
        lexer->advance(lexer, false);
        if (lexer->lookahead != '/') {
            return false;
        }
        while (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
            lexer->advance(lexer, false);
        }
    }
}

static uint32_t count_indent(TSLexer *lexer) {
    uint32_t count = 0;
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
        lexer->advance(lexer, false);
        count += 1;
    }
    return count;
}

// The quote that opens a block, where it ends its line and another closes it.
static bool scan_block_start(Scanner *scanner, TSLexer *lexer) {
    lexer->advance(lexer, false);
    lexer->mark_end(lexer);
    lexer->result_symbol = BLOCK_START;
    count_indent(lexer);
    if (lexer->lookahead == '\r') {
        lexer->advance(lexer, false);
    }
    uint32_t shared = UINT32_MAX;
    for (uint32_t lines = 0; lexer->lookahead == '\n'; lines += 1) {
        lexer->advance(lexer, false);
        uint32_t indent = count_indent(lexer);
        if (lexer->lookahead == '\r') {
            lexer->advance(lexer, false);
        }
        if (lexer->lookahead == '\n') {
            continue;
        }
        if (indent <= scanner->margin) {
            scanner->indent = shared;
            scanner->lines = lines;
            scanner->is_in_block = true;
            scanner->is_opening = true;
            return lexer->lookahead == '"';
        }
        shared = indent < shared ? indent : shared;
        while (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
            lexer->advance(lexer, false);
        }
    }
    return false;
}

static bool is_hex_digit(int32_t c) {
    return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
}

// What follows the backslash of an escape.
static void take_escape(TSLexer *lexer) {
    int32_t name = lexer->lookahead;
    lexer->advance(lexer, false);
    if (name == 'x') {
        for (uint32_t at = 0; at < 2 && is_hex_digit(lexer->lookahead); at += 1) {
            lexer->advance(lexer, false);
        }
    } else if (name == 'u' && lexer->lookahead == '{') {
        do {
            lexer->advance(lexer, false);
        } while (is_hex_digit(lexer->lookahead));
        if (lexer->lookahead == '}') {
            lexer->advance(lexer, false);
        }
    }
}

// The next token of a block, after its opening quote.
static bool scan_block(Scanner *scanner, TSLexer *lexer) {
    if (scanner->is_opening) {
        while (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
            lexer->advance(lexer, true);
        }
        lexer->advance(lexer, true);
        scanner->is_opening = false;
        scanner->is_at_line_start = true;
    }
    if (scanner->is_at_line_start) {
        for (uint32_t at = 0; at < scanner->indent && is_blank(lexer->lookahead); at += 1) {
            lexer->advance(lexer, true);
        }
        scanner->is_at_line_start = false;
    }

    bool has_text = false;
    while (scanner->lines > 0 && !lexer->eof(lexer)) {
        lexer->mark_end(lexer);
        if (lexer->lookahead == '$') {
            lexer->advance(lexer, false);
            if (lexer->lookahead == '{') {
                if (!has_text) {
                    lexer->advance(lexer, false);
                    lexer->mark_end(lexer);
                }
                lexer->result_symbol = has_text ? BLOCK_TEXT : BLOCK_SUBST;
                return true;
            }
            has_text = true;
            continue;
        }
        if (lexer->lookahead == '\\') {
            if (!has_text) {
                lexer->advance(lexer, false);
                take_escape(lexer);
                lexer->mark_end(lexer);
            }
            lexer->result_symbol = has_text ? BLOCK_TEXT : BLOCK_ESCAPE;
            return true;
        }
        if (lexer->lookahead == '\r') {
            lexer->advance(lexer, false);
        }
        if (lexer->lookahead == '\n') {
            if (has_text) {
                lexer->result_symbol = BLOCK_TEXT;
                return true;
            }
            scanner->lines -= 1;
            if (scanner->lines == 0) {
                break;
            }
            lexer->advance(lexer, false);
            lexer->mark_end(lexer);
            scanner->is_at_line_start = true;
            lexer->result_symbol = BLOCK_LINE;
            return true;
        }
        lexer->advance(lexer, false);
        has_text = true;
    }

    // The line end before the closing quote is no part of the text.
    while (is_blank(lexer->lookahead) || lexer->lookahead == '\n') {
        lexer->advance(lexer, true);
    }
    if (lexer->lookahead != '"') {
        return false;
    }
    lexer->advance(lexer, false);
    lexer->mark_end(lexer);
    // Equal places are to have equal states, by which an edit takes over what was parsed before it.
    *scanner = (Scanner){.margin = scanner->margin};
    lexer->result_symbol = BLOCK_END;
    return true;
}

// Whether the line that starts here goes on with the statement before it.
static bool continues_statement(TSLexer *lexer) {
    if (!skip_trivia(lexer)) {
        return false;
    }
    int32_t c = lexer->lookahead;
    return c == '.' || c == ')' || c == ']' || c == '>';
}

typedef enum {
    // What a list of types may have in it, and an operand may start with.
    OPERAND,
    // The other tokens that a list of types may have in it.
    IN_TYPES,
    // One more `<` after a name.
    OPEN,
    CLOSE,
    // `(` or `[`, and `{`.
    GROUP,
    BLOCK,
    OTHER,
} Kind;

typedef struct {
    TSLexer *lexer;
    // Whether the last token is a name, and whether one before a line's end closes a statement there.
    bool is_after_name;
    bool is_after_end;
    // Whether it is `fn`, whose effects may follow.
    bool is_after_fn;
} Look;

static bool take(TSLexer *lexer, int32_t c) {
    if (lexer->lookahead != c) {
        return false;
    }
    lexer->advance(lexer, false);
    return true;
}

static void skip_text(TSLexer *lexer);

// Passes a group after what opens it, with all that is in it.
static void skip_group(TSLexer *lexer) {
    uint32_t depth = 1;
    while (depth > 0 && skip_trivia(lexer) && !lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;
        lexer->advance(lexer, false);
        if (c == '(' || c == '[' || c == '{') {
            depth += 1;
        } else if (c == ')' || c == ']' || c == '}') {
            depth -= 1;
        } else if (c == '"') {
            skip_text(lexer);
        } else if (c == '\'') {
            take(lexer, '\\');
            lexer->advance(lexer, false);
        }
    }
}

// Passes a text of one line after the quote that opens it.
static void skip_text(TSLexer *lexer) {
    while (!lexer->eof(lexer) && lexer->lookahead != '\n' && !take(lexer, '"')) {
        if (take(lexer, '$')) {
            if (take(lexer, '{')) {
                skip_group(lexer);
            }
        } else {
            take(lexer, '\\');
            lexer->advance(lexer, false);
        }
    }
}

static Kind scan_word_kind(Look *look) {
    static const char *const VALUES[] = {"true", "false"};
    static const char *const IN_LISTS[] = {
        "mut", "dyn", "fn", "async", "extern", "unsafe", "static",
    };
    static const char *const OTHERS[] = {
        "await", "break", "catch", "comptime", "continue", "defer", "drop", "effect", "else",   "enum",
        "export", "fail", "for",   "if",       "impl",     "in",    "is",     "let",    "loop",
        "match",  "move", "pub",   "return",   "struct",   "trait", "use",    "while",  "with",
    };
    char word[16] = {0};
    for (uint32_t at = 0; is_word_part(look->lexer->lookahead); at += 1) {
        if (at + 1 < sizeof(word)) {
            word[at] = (char)look->lexer->lookahead;
        }
        look->lexer->advance(look->lexer, false);
    }
    look->is_after_end = true;
    for (uint32_t at = 0; at < sizeof(VALUES) / sizeof(*VALUES); at += 1) {
        if (strcmp(word, VALUES[at]) == 0) {
            return OPERAND;
        }
    }
    for (uint32_t at = 0; at < sizeof(IN_LISTS) / sizeof(*IN_LISTS); at += 1) {
        if (strcmp(word, IN_LISTS[at]) == 0) {
            look->is_after_end = strcmp(word, "static") == 0;
            look->is_after_fn = strcmp(word, "fn") == 0;
            return IN_TYPES;
        }
    }
    for (uint32_t at = 0; at < sizeof(OTHERS) / sizeof(*OTHERS); at += 1) {
        if (strcmp(word, OTHERS[at]) == 0) {
            return OTHER;
        }
    }
    look->is_after_name = !(word[0] >= '0' && word[0] <= '9') && strcmp(word, "_") != 0;
    return OPERAND;
}

// The next token, but for what is in a group or a text.
static Kind scan_kind(Look *look) {
    TSLexer *lexer = look->lexer;
    bool is_after_name = look->is_after_name;
    bool is_after_end = look->is_after_end;
    look->is_after_name = false;
    if (is_word_part(lexer->lookahead)) {
        return scan_word_kind(look);
    }
    look->is_after_end = false;
    int32_t c = lexer->lookahead;
    lexer->advance(lexer, false);
    switch (c) {
    case '\'':
        take(lexer, '\\');
        while (!lexer->eof(lexer) && lexer->lookahead != '\n' && !take(lexer, '\'')) {
            lexer->advance(lexer, false);
        }
        look->is_after_end = true;
        return OPERAND;
    case '"':
        skip_text(lexer);
        look->is_after_end = true;
        return OPERAND;
    case '(':
    case '[':
        return GROUP;
    case '{':
        return BLOCK;
    case '$':
        return take(lexer, '{') ? GROUP : OTHER;
    case ',':
        return IN_TYPES;
    case '.':
        return lexer->lookahead == '.' ? OTHER : IN_TYPES;
    case '=':
        return lexer->lookahead == '=' || lexer->lookahead == '>' ? OTHER : IN_TYPES;
    case '<':
        return is_after_name && lexer->lookahead != '<' && lexer->lookahead != '=' ? OPEN : OTHER;
    case '>':
        return CLOSE;
    case '&':
        // Before a type, and no operator between two.
        take(lexer, '&');
        return is_after_end || lexer->lookahead == '=' ? OTHER : IN_TYPES;
    case '-':
        return take(lexer, '>') || lexer->lookahead != '=' ? IN_TYPES : OTHER;
    case '+':
    case '*':
    case '/':
    case '%':
        return lexer->lookahead == '=' ? OTHER : IN_TYPES;
    default:
        return OTHER;
    }
}

// Whether an operand of a comparison starts here, on the line of a `>`.
static bool starts_operand(TSLexer *lexer) {
    while (is_blank(lexer->lookahead)) {
        lexer->advance(lexer, false);
    }
    int32_t c = lexer->lookahead;
    if (is_word_part(c) || c == '"' || c == '\'' || c == '[') {
        Look look = {.lexer = lexer};
        return c == '[' || scan_kind(&look) == OPERAND;
    }
    if (c != '-' && c != '!' && c != '*' && c != '&') {
        return false;
    }
    lexer->advance(lexer, false);
    return lexer->lookahead != '=' && lexer->lookahead != '>' && (c != '&' || lexer->lookahead != '&');
}

// Whether a list of types stands after its `<`: a `>` closes it, and no operand of a comparison follows. A
// text of several lines is in none.
static bool scan_types(TSLexer *lexer) {
    Look look = {.lexer = lexer};
    uint32_t open = 1;
    for (;;) {
        uint32_t line = lexer->get_column(lexer);
        if (!skip_trivia(lexer) || lexer->eof(lexer)) {
            return false;
        }
        bool is_on_line = lexer->get_column(lexer) >= line;
        if (!is_on_line && look.is_after_end && lexer->lookahead != '.' && lexer->lookahead != '>') {
            return false;
        }
        bool is_after_fn = look.is_after_fn;
        look.is_after_fn = false;
        switch (scan_kind(&look)) {
        case OPERAND:
        case IN_TYPES:
            break;
        case OPEN:
            open += 1;
            break;
        case GROUP:
            skip_group(lexer);
            look.is_after_end = true;
            break;
        case CLOSE: {
            uint32_t count = 1;
            while (take(lexer, '>')) {
                count += 1;
            }
            if (lexer->lookahead == '=' || count > open || starts_operand(lexer)) {
                return false;
            }
            open -= count;
            if (open == 0) {
                return true;
            }
            // What starts no operand has not been passed, unless none may follow.
            look.is_after_end = true;
            break;
        }
        case BLOCK:
            if (!is_after_fn) {
                return false;
            }
            skip_group(lexer);
            break;
        case OTHER:
            return false;
        }
    }
}

// Whether what stands after a `{` is the effects of a call: names, then the `}` and a `(` on its line.
static bool scan_effects(TSLexer *lexer) {
    while (skip_trivia(lexer) && !lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;
        if (c == '}') {
            lexer->advance(lexer, false);
            while (is_blank(lexer->lookahead)) {
                lexer->advance(lexer, false);
            }
            return lexer->lookahead == '(';
        }
        if (!is_word_part(c) && c != '.' && c != ',' && c != '<' && c != '>' && c != '[' && c != ']') {
            return false;
        }
        lexer->advance(lexer, false);
    }
    return false;
}

bool tree_sitter_hype_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
    Scanner *scanner = payload;
    // Every token is valid at once only where the parser looks for a way on after an error.
    bool is_lost = valid_symbols[BLOCK_TEXT] && valid_symbols[NEWLINE];
    if (valid_symbols[BLOCK_TEXT] && !is_lost && scanner->is_in_block) {
        return scan_block(scanner, lexer);
    }
    // The letters of a name right behind a `}` of it.
    if (valid_symbols[NAME_REST] && !is_lost && is_word_part(lexer->lookahead)) {
        do {
            lexer->advance(lexer, false);
        } while (is_word_part(lexer->lookahead));
        lexer->mark_end(lexer);
        lexer->result_symbol = NAME_REST;
        return true;
    }
    while (is_blank(lexer->lookahead)) {
        lexer->advance(lexer, true);
    }

    if (valid_symbols[BLOCK_START] && lexer->lookahead == '"') {
        return scan_block_start(scanner, lexer);
    }

    // Each token is one character. What follows it is only looked at.
    if (lexer->lookahead == '\n') {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        scanner->margin = count_indent(lexer);
        bool ends = valid_symbols[NEWLINE] && !continues_statement(lexer);
        lexer->result_symbol = ends ? NEWLINE : LINE_BREAK;
        return ends || valid_symbols[LINE_BREAK];
    }

    if ((valid_symbols[TYPES_OPEN] || valid_symbols[LESS]) && lexer->lookahead == '<') {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        if (lexer->lookahead == '<' || lexer->lookahead == '=') {
            return false;
        }
        bool opens = valid_symbols[TYPES_OPEN] && (!valid_symbols[LESS] || scan_types(lexer));
        lexer->result_symbol = opens ? TYPES_OPEN : LESS;
        return opens || valid_symbols[LESS];
    }

    if (valid_symbols[EFFECTS_OPEN] && lexer->lookahead == '{') {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        lexer->result_symbol = EFFECTS_OPEN;
        return scan_effects(lexer);
    }

    int32_t c = lexer->lookahead;
    return valid_symbols[NAME_START] && is_word_part(c) && !(c >= '0' && c <= '9') && scan_name_start(lexer);
}
