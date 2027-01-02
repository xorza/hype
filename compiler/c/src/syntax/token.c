#include "token.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include <assert.h>
#include <string.h>

static const char *const symbols[] = {
    [T_BLANK] = "_",
    [T_ASYNC] = "async",
    [T_AWAIT] = "await",
    [T_BREAK] = "break",
    [T_CATCH] = "catch",
    [T_COMPTIME] = "comptime",
    [T_CONTINUE] = "continue",
    [T_DEFER] = "defer",
    [T_DROP] = "drop",
    [T_DYN] = "dyn",
    [T_EFFECT] = "effect",
    [T_ELSE] = "else",
    [T_ENUM] = "enum",
    [T_EXPORT] = "export",
    [T_EXTERN] = "extern",
    [T_FAIL] = "fail",
    [T_FALSE] = "false",
    [T_FN] = "fn",
    [T_FOR] = "for",
    [T_IF] = "if",
    [T_IMPL] = "impl",
    [T_IN] = "in",
    [T_IS] = "is",
    [T_LET] = "let",
    [T_LOOP] = "loop",
    [T_MATCH] = "match",
    [T_MOVE] = "move",
    [T_MUT] = "mut",
    [T_PUB] = "pub",
    [T_RETURN] = "return",
    [T_STATIC] = "static",
    [T_STRUCT] = "struct",
    [T_TRAIT] = "trait",
    [T_TRUE] = "true",
    [T_UNSAFE] = "unsafe",
    [T_USE] = "use",
    [T_WHILE] = "while",
    [T_WITH] = "with",
    [T_ELLIPSIS] = "...",
    [T_INCLUSIVE] = "..=",
    [T_DOTS] = "..",
    [T_DOT] = ".",
    [T_SHL_EQ] = "<<=",
    [T_LE] = "<=",
    [T_SHL] = "<<",
    [T_LT] = "<",
    [T_FAT_ARROW] = "=>",
    [T_EQ_EQ] = "==",
    [T_EQ] = "=",
    [T_ARROW] = "->",
    [T_MINUS_EQ] = "-=",
    [T_MINUS] = "-",
    [T_NE] = "!=",
    [T_BANG] = "!",
    [T_PLUS_EQ] = "+=",
    [T_PLUS] = "+",
    [T_STAR_EQ] = "*=",
    [T_STAR] = "*",
    [T_SLASH_EQ] = "/=",
    [T_SLASH] = "/",
    [T_PERCENT_EQ] = "%=",
    [T_PERCENT] = "%",
    [T_AND] = "&&",
    [T_AMP_EQ] = "&=",
    [T_AMP] = "&",
    [T_OR] = "||",
    [T_PIPE_EQ] = "|=",
    [T_PIPE] = "|",
    [T_CARET_EQ] = "^=",
    [T_CARET] = "^",
    [T_LP] = "(",
    [T_RP] = ")",
    [T_LB] = "[",
    [T_RB] = "]",
    [T_LC] = "{",
    [T_RC] = "}",
    [T_COMMA] = ",",
    [T_COLON] = ":",
    [T_AT] = "@",
    [T_QUESTION] = "?",
    [T_GT] = ">",
};

Text span_text(const Syntax *s, Span span) {
    return (Text){.data = s->file.text.data + span.start, .length = span.end - span.start};
}
const MadeToken *made_token(const Token *token) {
    const void *const made = token;
    return token && token->kind == T_MADE ? made : NULL;
}
const Token *written_token(const Token *token) {
    const MadeToken *made = made_token(token);
    return made && made->written ? made->written : token;
}
Text spelling(const Syntax *s, const Token *token) {
    const MadeToken *made = made_token(token);
    if (made) {
        return (Text){.data = made->text, .length = strlen(made->text)};
    }
    return span_text(s, token->span);
}
const char *token_text(const Syntax *s, const Token *token) {
    return copy_text(s->arena, spelling(s, token));
}

/// The first of the symbols that start with `byte`, which follow each other.
static Kind first_symbol(char byte) {
    switch (byte) {
    case '_':
        return T_BLANK;
    case 'a':
        return T_ASYNC;
    case 'b':
        return T_BREAK;
    case 'c':
        return T_CATCH;
    case 'd':
        return T_DEFER;
    case 'e':
        return T_EFFECT;
    case 'f':
        return T_FAIL;
    case 'i':
        return T_IF;
    case 'l':
        return T_LET;
    case 'm':
        return T_MATCH;
    case 'p':
        return T_PUB;
    case 'r':
        return T_RETURN;
    case 's':
        return T_STATIC;
    case 't':
        return T_TRAIT;
    case 'u':
        return T_UNSAFE;
    case 'w':
        return T_WHILE;
    case '.':
        return T_ELLIPSIS;
    case '<':
        return T_SHL_EQ;
    case '=':
        return T_FAT_ARROW;
    case '-':
        return T_ARROW;
    case '!':
        return T_NE;
    case '+':
        return T_PLUS_EQ;
    case '*':
        return T_STAR_EQ;
    case '/':
        return T_SLASH_EQ;
    case '%':
        return T_PERCENT_EQ;
    case '&':
        return T_AND;
    case '|':
        return T_OR;
    case '^':
        return T_CARET_EQ;
    case '(':
        return T_LP;
    case ')':
        return T_RP;
    case '[':
        return T_LB;
    case ']':
        return T_RB;
    case '{':
        return T_LC;
    case '}':
        return T_RC;
    case ',':
        return T_COMMA;
    case ':':
        return T_COLON;
    case '@':
        return T_AT;
    case '?':
        return T_QUESTION;
    case '>':
        return T_GT;
    default:
        return T_INVALID;
    }
}

const char *symbol(Kind kind) {
    assert(kind >= T_BLANK);
    return symbols[kind];
}

Kind keyword(Text word) {
    const Kind first = first_symbol(word.data[0]);
    if (first < T_BLANK || first > T_WITH) {
        return T_IDENT;
    }
    for (Kind i = first; symbols[i][0] == word.data[0]; ++i) {
        if (equals(word, symbols[i])) {
            return i;
        }
    }
    return T_IDENT;
}

Kind punctuation(Text rest, size_t *length) {
    *length = 1;
    const Kind first = first_symbol(rest.data[0]);
    if (first < T_ELLIPSIS) {
        return T_INVALID;
    }
    for (Kind i = first; i <= T_GT && symbols[i][0] == rest.data[0]; ++i) {
        const size_t n = strlen(symbols[i]);
        if (n <= rest.length && memcmp(rest.data, symbols[i], n) == 0) {
            *length = n;
            return i;
        }
    }
    return T_INVALID;
}

void diagnose(Syntax *s, Problem problem) {
    add_problem(s->arena, &s->problems, problem);
}

Note note_at(const Syntax *s, Span span, const char *text) {
    return (Note){.file = &s->file, .span = span, .text = text};
}

// Whether `at` is the word `local`. It is one before a declaration only, as much else is named so.
bool is_local(const Syntax *s, const Token *at) {
    if (at->kind != T_IDENT || !equals(spelling(s, at), "local")) {
        return false;
    }
    switch (at[1].kind) {
    case T_IDENT:
    case T_FN:
    case T_ASYNC:
    case T_UNSAFE:
    case T_EXTERN:
    case T_LET:
    case T_MUT:
    case T_COMPTIME:
    case T_STRUCT:
    case T_ENUM:
    case T_TRAIT:
    case T_EFFECT:
    case T_IMPL:
    case T_USE:
    case T_PUB:
    case T_EXPORT:
        return true;
    default:
        return false;
    }
}

// Whether `at` is the word `gpu`. It is one among the words before the `fn` of a function only.
bool is_gpu(const Syntax *s, const Token *at) {
    if (at->kind != T_IDENT || !equals(spelling(s, at), "gpu")) {
        return false;
    }
    switch (at[1].kind) {
    case T_FN:
    case T_COMPTIME:
    case T_ASYNC:
    case T_UNSAFE:
    case T_EXTERN:
    case T_PUB:
    case T_EXPORT:
        return true;
    default:
        return false;
    }
}
