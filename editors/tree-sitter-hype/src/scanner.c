// The tokens the compiler tells apart by looking further than one token ahead.
//
// A line end closes a statement. The compiler's lexer emits one after a token that can end a
// statement, unless the next line starts with `.`, `)`, `]` or `uses`. Here the parser says
// whether a statement may end, which is the same question for a text the compiler accepts.
//
// A comma goes on the `uses` list of a function type only before `impl` or `dyn`
// (`Parser::uses`), so `f: fn() uses dyn Out, n: i32` is two parameters.
//
// A block is a text of several lines between two runs of quotes (`Block` of the compiler's
// lexer). The line that closes it says what white space each line loses, so its opening quotes
// read on to that line, and what they found is the scanner's state until the block ends.

#include <string.h>

#include "tree_sitter/alloc.h"
#include "tree_sitter/parser.h"

enum TokenType {
    NEWLINE,
    EFFECT_COMMA,
    BLOCK_START,
    BLOCK_TEXT,
    BLOCK_LINE,
    BLOCK_SUBST,
    BLOCK_END,
};

// The block the scanner is in.
typedef struct {
    // The quotes that open it, or 0 outside one.
    uint32_t quotes;
    // The blanks before its closing quotes.
    uint32_t indent;
    // The lines of text still to end, the current one counted.
    uint32_t lines;
    // Whether the line end after the opening quotes is still to pass.
    bool is_opening;
    // Whether the white space a line loses is still to pass.
    bool is_at_line_start;
} Block;

void *tree_sitter_hype_external_scanner_create(void) {
    return ts_calloc(1, sizeof(Block));
}

void tree_sitter_hype_external_scanner_destroy(void *payload) {
    ts_free(payload);
}

unsigned tree_sitter_hype_external_scanner_serialize(void *payload, char *buffer) {
    memcpy(buffer, payload, sizeof(Block));
    return sizeof(Block);
}

void tree_sitter_hype_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
    memset(payload, 0, sizeof(Block));
    if (length == sizeof(Block)) {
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

static uint32_t take_quotes(TSLexer *lexer) {
    uint32_t count = 0;
    while (lexer->lookahead == '"') {
        lexer->advance(lexer, false);
        count += 1;
    }
    return count;
}

// The quotes that open a block, where three or more stand here and as many close it.
static bool scan_block_start(Block *block, TSLexer *lexer) {
    uint32_t quotes = take_quotes(lexer);
    if (quotes < 3) {
        return false;
    }
    lexer->mark_end(lexer);
    lexer->result_symbol = BLOCK_START;
    for (uint32_t lines = 0; !lexer->eof(lexer); lines += 1) {
        while (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
            lexer->advance(lexer, false);
        }
        lexer->advance(lexer, false);
        uint32_t indent = 0;
        while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
            lexer->advance(lexer, false);
            indent += 1;
        }
        if (take_quotes(lexer) >= quotes) {
            *block = (Block){
                .quotes = quotes,
                .indent = indent,
                .lines = lines,
                .is_opening = true,
            };
            return true;
        }
    }
    return false;
}

// The next token of a block, after its opening quotes.
static bool scan_block(Block *block, TSLexer *lexer) {
    if (block->is_opening) {
        while (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
            lexer->advance(lexer, true);
        }
        lexer->advance(lexer, true);
        block->is_opening = false;
        block->is_at_line_start = true;
    }
    if (block->is_at_line_start) {
        for (uint32_t at = 0; at < block->indent && is_blank(lexer->lookahead); at += 1) {
            lexer->advance(lexer, true);
        }
        block->is_at_line_start = false;
    }

    bool has_text = false;
    while (block->lines > 0 && !lexer->eof(lexer)) {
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
        if (lexer->lookahead == '\r') {
            lexer->advance(lexer, false);
        }
        if (lexer->lookahead == '\n') {
            if (has_text) {
                lexer->result_symbol = BLOCK_TEXT;
                return true;
            }
            block->lines -= 1;
            if (block->lines == 0) {
                break;
            }
            lexer->advance(lexer, false);
            lexer->mark_end(lexer);
            block->is_at_line_start = true;
            lexer->result_symbol = BLOCK_LINE;
            return true;
        }
        lexer->advance(lexer, false);
        has_text = true;
    }

    // The line end before the closing quotes is no part of the text.
    while (is_blank(lexer->lookahead) || lexer->lookahead == '\n') {
        lexer->advance(lexer, true);
    }
    if (take_quotes(lexer) < block->quotes) {
        return false;
    }
    lexer->mark_end(lexer);
    *block = (Block){0};
    lexer->result_symbol = BLOCK_END;
    return true;
}

bool tree_sitter_hype_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
    Block *block = payload;
    // Every token is valid at once only where the parser looks for a way on after an error.
    if (valid_symbols[BLOCK_TEXT] && !valid_symbols[NEWLINE] && block->quotes > 0) {
        return scan_block(block, lexer);
    }
    while (is_blank(lexer->lookahead)) {
        lexer->advance(lexer, true);
    }

    if (valid_symbols[BLOCK_START] && lexer->lookahead == '"') {
        return scan_block_start(block, lexer);
    }

    // Each token is one character. What follows it is only looked at.
    if (valid_symbols[NEWLINE] && lexer->lookahead == '\n') {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        lexer->result_symbol = NEWLINE;
        if (!skip_trivia(lexer)) {
            return true;
        }
        if (lexer->lookahead == '.' || lexer->lookahead == ')' || lexer->lookahead == ']') {
            return false;
        }
        return !scan_word(lexer, "uses");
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
