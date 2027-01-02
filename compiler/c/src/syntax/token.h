#pragma once
#include "base/arena.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"

typedef enum {
    T_EOF,
    T_INVALID,
    T_IDENT,
    // The name that the pieces of one give, which stands nowhere in the source.
    T_MADE,
    T_INT,
    T_FLOAT,
    T_CHAR,
    T_STR_START,
    T_STR_TEXT,
    T_OPEN,
    T_FORMAT,
    T_CLOSE,
    T_STR_END,
    T_BLOCK_START,
    T_BLOCK_TEXT,
    T_BLOCK_LINE,
    T_BLOCK_END,
    // The `${` of a name, which a `}` closes.
    T_NAME_OPEN,
    T_DOC,
    T_MODULE_DOC,
    T_NL,
    T_BLANK,
    T_ASYNC,
    T_AWAIT,
    T_BREAK,
    T_CATCH,
    T_COMPTIME,
    T_CONTINUE,
    T_DEFER,
    T_DROP,
    T_DYN,
    T_EFFECT,
    T_ELSE,
    T_ENUM,
    T_EXPORT,
    T_EXTERN,
    T_FAIL,
    T_FALSE,
    T_FN,
    T_FOR,
    T_IF,
    T_IMPL,
    T_IN,
    T_IS,
    T_LET,
    T_LOOP,
    T_MATCH,
    T_MOVE,
    T_MUT,
    T_PUB,
    T_RETURN,
    T_STATIC,
    T_STRUCT,
    T_TRAIT,
    T_TRUE,
    T_UNSAFE,
    T_USE,
    T_WHILE,
    T_WITH,
    // The marks that start with one byte follow each other, the longest first.
    T_ELLIPSIS,
    T_INCLUSIVE,
    T_DOTS,
    T_DOT,
    T_SHL_EQ,
    T_LE,
    T_SHL,
    T_LT,
    T_FAT_ARROW,
    T_EQ_EQ,
    T_EQ,
    T_ARROW,
    T_MINUS_EQ,
    T_MINUS,
    T_NE,
    T_BANG,
    T_PLUS_EQ,
    T_PLUS,
    T_STAR_EQ,
    T_STAR,
    T_SLASH_EQ,
    T_SLASH,
    T_PERCENT_EQ,
    T_PERCENT,
    T_AND,
    T_AMP_EQ,
    T_AMP,
    T_OR,
    T_PIPE_EQ,
    T_PIPE,
    T_CARET_EQ,
    T_CARET,
    T_LP,
    T_RP,
    T_LB,
    T_RB,
    T_LC,
    T_RC,
    T_COMMA,
    T_COLON,
    T_AT,
    T_QUESTION,
    T_GT
} Kind;
typedef struct {
    uint8_t kind;
    // Even a malformed Unicode escape can have at most six hex digits.
    uint8_t character[3];
    Span span;
} Token;

// A `T_MADE`, whose span is that of its pieces.
typedef struct {
    Token token;
    const char *text;
    // Of the name of a function that a loop makes, the first token of it as it is written, and what
    // the names of its loops stand for.
    const Token *written;
    const struct MadeFor *turns;
} MadeToken;
typedef struct MadeFor MadeFor;
// `token` as one, or NULL.
const MadeToken *made_token(const Token *token);
// What `token` is written as, by which the markers of what it names are known.
const Token *written_token(const Token *token);

static inline uint32_t token_character(const Token *token) {
    return token->character[0] | (uint32_t)token->character[1] << 8U |
           (uint32_t)token->character[2] << 16U;
}

typedef struct {
    Arena *arena;
    Source file;
    Token *tokens;
    size_t count;
    Problems problems;
} Syntax;

void diagnose(Syntax *s, Problem problem);
Note note_at(const Syntax *s, Span span, const char *text);
Text span_text(const Syntax *s, Span span);
Text spelling(const Syntax *s, const Token *token);
const char *token_text(const Syntax *s, const Token *token);
// How a word or a mark is written.
const char *symbol(Kind kind);
Kind keyword(Text word);
Kind punctuation(Text rest, size_t *length);
bool is_local(const Syntax *s, const Token *at);
bool is_gpu(const Syntax *s, const Token *at);
