// The two tokens the compiler tells apart by looking further than one token ahead.
//
// A line end closes a statement. The compiler's lexer emits one after a token that can end a
// statement, unless the next line starts with `.`, `)` or `]`. Here the parser says whether a
// statement may end, which is the same question for a text the compiler accepts.
//
// A comma goes on a `uses` list only before a name with no `:` after it (`Parser::uses`), so
// `f: fn() uses Out, n: i32` is two parameters.

#include "tree_sitter/parser.h"

enum TokenType {
    NEWLINE,
    EFFECT_COMMA,
};

// `TokenKind::of_word`: the words that are no name. `KEYWORDS` of `grammar.js` holds all but `_`.
static const char *const NOT_NAMES[] = {
    "_",      "break", "catch",  "comptime", "continue", "defer", "dyn",    "effect", "else",
    "enum",   "extern", "fail",  "false",    "fn",       "for",   "if",     "impl",   "in",
    "let",    "loop",  "match",  "move",     "mut",      "pub",   "return", "struct", "trait",
    "true",   "unsafe", "use",   "uses",     "while",    "with",
};

enum {
    NOT_NAME_COUNT = sizeof(NOT_NAMES) / sizeof(NOT_NAMES[0]),
    // `comptime` and `continue`.
    NOT_NAME_LEN_MAX = 8,
};

void *tree_sitter_hyperion_external_scanner_create(void) {
    return NULL;
}

void tree_sitter_hyperion_external_scanner_destroy(void *payload) {
    (void)payload;
}

unsigned tree_sitter_hyperion_external_scanner_serialize(void *payload, char *buffer) {
    (void)payload;
    (void)buffer;
    return 0;
}

void tree_sitter_hyperion_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
    (void)payload;
    (void)buffer;
    (void)length;
}

static bool is_blank(int32_t c) {
    return c == ' ' || c == '\t' || c == '\r';
}

static bool starts_word(int32_t c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';
}

static bool is_word_part(int32_t c) {
    return starts_word(c) || (c >= '0' && c <= '9');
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

// Takes a word and says whether it is a name.
static bool scan_name(TSLexer *lexer) {
    char word[NOT_NAME_LEN_MAX + 1];
    unsigned len = 0;
    while (is_word_part(lexer->lookahead)) {
        if (len <= NOT_NAME_LEN_MAX) {
            word[len] = (char)lexer->lookahead;
        }
        len += 1;
        lexer->advance(lexer, false);
    }
    if (len > NOT_NAME_LEN_MAX) {
        return true;
    }
    for (unsigned i = 0; i < NOT_NAME_COUNT; i += 1) {
        const char *not_name = NOT_NAMES[i];
        unsigned at = 0;
        while (at < len && not_name[at] == word[at]) {
            at += 1;
        }
        if (at == len && not_name[at] == '\0') {
            return false;
        }
    }
    return true;
}

bool tree_sitter_hyperion_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
    (void)payload;
    while (is_blank(lexer->lookahead)) {
        lexer->advance(lexer, true);
    }

    // Each token is one character. What follows it is only looked at.
    if (valid_symbols[NEWLINE] && lexer->lookahead == '\n') {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        lexer->result_symbol = NEWLINE;
        if (!skip_trivia(lexer)) {
            return true;
        }
        return lexer->lookahead != '.' && lexer->lookahead != ')' && lexer->lookahead != ']';
    }

    if (valid_symbols[EFFECT_COMMA] && lexer->lookahead == ',') {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        lexer->result_symbol = EFFECT_COMMA;
        if (!skip_trivia(lexer) || !starts_word(lexer->lookahead) || !scan_name(lexer)) {
            return false;
        }
        // A line end after the name is a token of its own, or none: either way no `:`.
        while (is_blank(lexer->lookahead)) {
            lexer->advance(lexer, false);
        }
        return lexer->lookahead != ':';
    }

    return false;
}
