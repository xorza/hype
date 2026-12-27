// The tokens the compiler tells apart by looking further than one token ahead.
//
// A line end closes a statement. The compiler's lexer emits one after a token that can end a
// statement, unless the next line starts with `.`, `)`, `]` or `uses`. Here the parser says
// whether a statement may end, which is the same question for a text the compiler accepts.
//
// A comma goes on the `uses` list of a function type only before `dyn`
// (`Parser::uses`), so `f: fn() uses dyn Out, n: i32` is two parameters.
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
    EFFECT_COMMA,
    BLOCK_START,
    BLOCK_TEXT,
    BLOCK_LINE,
    BLOCK_ESCAPE,
    BLOCK_SUBST,
    BLOCK_END,
    // A line end that closes nothing, which may stand anywhere.
    LINE_BREAK,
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
    return c == '.' || c == ')' || c == ']' || scan_word(lexer, "uses");
}

bool tree_sitter_hype_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
    Scanner *scanner = payload;
    // Every token is valid at once only where the parser looks for a way on after an error.
    bool is_lost = valid_symbols[BLOCK_TEXT] && valid_symbols[NEWLINE];
    if (valid_symbols[BLOCK_TEXT] && !is_lost && scanner->is_in_block) {
        return scan_block(scanner, lexer);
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

    if (valid_symbols[EFFECT_COMMA] && lexer->lookahead == ',') {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        lexer->result_symbol = EFFECT_COMMA;
        if (!skip_trivia(lexer)) {
            return false;
        }
        return scan_word(lexer, "dyn");
    }

    return false;
}
