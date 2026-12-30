#pragma once
#include "source/source.h"
typedef enum {
    T_EOF,
    T_INVALID,
    T_IDENT,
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

static inline uint32_t token_character(const Token *token) {
    return token->character[0] | (uint32_t)token->character[1] << 8U |
           (uint32_t)token->character[2] << 16U;
}

typedef enum {
    ERR_BYTE_ORDER_MARK,
    ERR_INVALID_CHARACTER,
    ERR_UNTERMINATED_STRING,
    ERR_UNTERMINATED_BLOCK,
    ERR_BLOCK_INDENT,
    ERR_UNTERMINATED_SUBST,
    ERR_TRIPLE_QUOTES,
    ERR_STRAY_DOC,
    ERR_DOC_AFTER_CODE,
    ERR_MODULE_DOC_BELOW,
    ERR_UNTERMINATED_CHAR,
    ERR_NOT_ONE_CHAR,
    ERR_UNKNOWN_ESCAPE,
    ERR_INVALID_ESCAPE,
    ERR_NO_DIGITS,
    ERR_INVALID_DIGIT,
    ERR_MISPLACED_UNDERSCORE,
    ERR_SUFFIX_WITHOUT_UNDERSCORE,
    ERR_UNKNOWN_SUFFIX,
    ERR_INT_SUFFIX_ON_FLOAT,
    ERR_FLOAT_SUFFIX_ON_PREFIXED,
    ERR_UNMARKABLE,
    ERR_WHEN_TWICE,
    ERR_WHEN_PLACE,
    ERR_VARIADIC_NOT_LAST,
    ERR_WORD_ORDER,
    ERR_PUB_OF_OTHER,
    ERR_TEST_NAME,
    ERR_BENCH_NAME,
    ERR_LIBRARY_NAME,
    ERR_UNCLOSED,
    ERR_ITEM_IN_BODY,
    ERR_VARIANT_IN_BRACES,
    ERR_LET_CONDITION,
    ERR_COMPTIME_MATCH_IN_LIST,
    ERR_COMPTIME_IN_PICKED_ARMS,
    ERR_FROM_IN_PARENS,
    ERR_GENERIC_EFFECT,
    ERR_COMPTIME_FN,
    ERR_COMPTIME_PARAM,
    ERR_COMPTIME_IN_ANGLES,
    ERR_TYPES_IN_BRACKETS,
    ERR_EMPTY_TYPES,
    ERR_EMPTY_EFFECTS,
    ERR_EMPTY_FIELDS,
    ERR_COMMA_IN_PARENS,
    ERR_IMPL_OF_EFFECT,
    ERR_AWAIT_OF_NO_CALL,
    ERR_CHAINED_COMPARISON,
    ERR_LET_MUT,
    ERR_VARIANT_FIRST,
    ERR_NAME_WITHOUT_WORD,
    ERR_SECOND_WORD,
    ERR_ARM_GOES_ON,
    ERR_CHAINED_RANGE,
    ERR_MINUS_BEFORE_NUMBER,
    ERR_ASSIGNMENT_AS_VALUE,
    ERR_STATED_BEFORE_ARGUMENT,
    ERR_AFTER_BLOCK,
    ERR_LONG_FALLBACK,
    ERR_BLOCK_AS_ARM,
    ERR_NOT_BEFORE_COMPARISON,
    ERR_OPERATOR_TWICE,
    ERR_NEEDLESS_PARENS,
    ERR_WHILE_TRUE,
    ERR_UNIT_RESULT,
    ERR_ONE_IN_BRACES,
    ERR_LEADING_ZERO,
    ERR_EXPONENT_FORM,
    ERR_TOO_DEEP,
    ERR_TOO_LONG,
    ERR_HIDDEN,
    ERR_EXPECTED
} SyntaxError;
typedef enum {
    EXPECT_TOKEN,
    EXPECT_COMMA_OR,
    EXPECT_ITEM,
    EXPECT_EXPRESSION,
    EXPECT_FILE_END,
    EXPECT_LINE_END
} Expected;
typedef struct {
    const Source *file;
    Span span;
    const char *text;
} Note;
typedef struct {
    Span span;
    SyntaxError error;
    Expected expected;
    Kind want, found;
    const char *text;
    // What a person is to write, where the text ends in that: lines, each with its end.
    const char *lines;
    const Source *note_file;
    Span note_span;
    const char *note;
    const Note *more_notes;
    size_t note_count, order;
    bool warning;
    // It is wrong with a declaration, whatever instance is the first to need that.
    bool of_declaration;
    // It tells of a use of an item where its condition is not known to hold.
    bool unavailable;
    enum { AT_SPAN, AT_FILE } place;
} Problem;
typedef struct {
    Arena *arena;
    Source file;
    Token *tokens;
    size_t count;
    Problem *problems;
    size_t problem_count, error_count, capacity;
} Syntax;

void diagnose(Syntax *s, Problem problem);
// `problem` with `note`, which has no place, after its others, where there is one.
Problem with_note(Arena *arena, Problem problem, const char *note);
Text span_text(const Syntax *s, Span span);
Text spelling(const Syntax *s, const Token *token);
const char *token_text(const Syntax *s, const Token *token);
Kind keyword(Text word);
Kind punctuation(Text rest, size_t *length);
void report(Syntax *s, Buffer *out);
void decode_piece(Syntax *s, const Token *token, Buffer *out);
void lex(Syntax *s);
// Whether a line may end after `k`, which ends a statement there.
bool ends_statement(Kind k);
bool is_local(const Syntax *s, const Token *at);
// Whether `suffix` names an integer type, `u8` or `isize`.
bool int_suffix(Text suffix);
