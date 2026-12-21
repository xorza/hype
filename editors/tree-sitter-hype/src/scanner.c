// The two tokens the compiler tells apart by looking further than one token ahead.
//
// A line end closes a statement. The compiler's lexer emits one after a token that can end a
// statement, unless the next line starts with `.`, `)` or `]`. Here the parser says whether a
// statement may end, which is the same question for a text the compiler accepts.
//
// A comma goes on the `uses` list of a function type only before `impl` or `dyn`
// (`Parser::uses`), so `f: fn() uses dyn Out, n: i32` is two parameters.

#include "tree_sitter/parser.h"

enum TokenType {
    NEWLINE,
    EFFECT_COMMA,
};

void *tree_sitter_hype_external_scanner_create(void) {
    return NULL;
}

void tree_sitter_hype_external_scanner_destroy(void *payload) {
    (void)payload;
}

unsigned tree_sitter_hype_external_scanner_serialize(void *payload, char *buffer) {
    (void)payload;
    (void)buffer;
    return 0;
}

void tree_sitter_hype_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
    (void)payload;
    (void)buffer;
    (void)length;
}

static bool is_blank(int32_t c) {
    return c == ' ' || c == '\t' || c == '\r';
}

static bool is_word_part(int32_t c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_';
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

// Takes the word here where it is `word`, and says whether it was.
static bool scan_word(TSLexer *lexer, const char *word) {
    for (; *word != '\0'; word += 1) {
        if (lexer->lookahead != *word) {
            return false;
        }
        lexer->advance(lexer, false);
    }
    return !is_word_part(lexer->lookahead);
}

bool tree_sitter_hype_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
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
        if (!skip_trivia(lexer)) {
            return false;
        }
        // The two words start with different letters, so one is tried.
        return scan_word(lexer, lexer->lookahead == 'i' ? "impl" : "dyn");
    }

    return false;
}
