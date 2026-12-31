#include "token.h"
#include "base/arena.h"
#include "source/source.h"
#include "source/text.h"
#include <stdlib.h>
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
Text spelling(const Syntax *s, const Token *token) {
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
    if (s->problem_count == s->capacity) {
        s->capacity = s->capacity ? s->capacity * 2 : 8;
        Problem *next = NEW(s->arena, Problem, s->capacity);
        if (s->problem_count) {
            memcpy(next, s->problems, sizeof(Problem) * s->problem_count);
        }
        s->problems = next;
    }
    if (!problem.warning) {
        s->error_count++;
    }
    problem.order = s->problem_count;
    s->problems[s->problem_count++] = problem;
}

Problem with_note(Arena *arena, Problem problem, const char *note) {
    if (!note) {
        return problem;
    }
    Note *notes = NEW(arena, Note, problem.note_count + 1);
    if (problem.note_count) {
        memcpy(notes, problem.more_notes, sizeof(Note) * problem.note_count);
    }
    notes[problem.note_count++] = (Note){.text = note};
    problem.more_notes = notes;
    return problem;
}

static void describe(Buffer *out, Kind kind) {
    static const char *const what[] = {
        [T_EOF] = "the end of the file",
        [T_INVALID] = "an unknown character",
        [T_IDENT] = "a name",
        [T_INT] = "a number",
        [T_FLOAT] = "a number",
        [T_CHAR] = "a character literal",
        [T_STR_START] = "a string",
        [T_STR_TEXT] = "a string's text",
        [T_OPEN] = "`${` in a string",
        [T_FORMAT] = "a format",
        [T_CLOSE] = "`}` of a substitution",
        [T_STR_END] = "the end of a string",
        [T_BLOCK_START] = "a block of text",
        [T_BLOCK_TEXT] = "a block's text",
        [T_BLOCK_LINE] = "a block's text",
        [T_BLOCK_END] = "the end of a block of text",
        [T_DOC] = "documentation",
        [T_MODULE_DOC] = "documentation",
        [T_NL] = "the end of the line",
    };
    if (kind < T_BLANK) {
        write_string(out, what[kind]);
    } else {
        write_string(out, "`");
        write_string(out, symbols[kind]);
        write_string(out, "`");
    }
}

static void message(const Syntax *s, Problem problem, Buffer *out) {
    static const char *const messages[] = {
        [ERR_BYTE_ORDER_MARK] =
            "this file starts with a byte order mark: run `hype fmt` to remove it",
        [ERR_UNTERMINATED_STRING] = "the string is not closed on its line",
        [ERR_UNTERMINATED_BLOCK] =
            "the text is not closed: the `\"` that closes it starts a line as far in as this one",
        [ERR_BLOCK_INDENT] =
            "the lines of a text start with the same white space, of spaces or of tabs",
        [ERR_UNTERMINATED_SUBST] = "the substitution is not closed on its line",
        [ERR_TRIPLE_QUOTES] =
            ("a text of several lines starts after a `\"` that ends its line, and "
             "a `\"` that starts a line as far in closes it"),
        [ERR_STRAY_DOC] =
            "`///` stands right before an item, a field or a variant, above its attributes",
        [ERR_DOC_AFTER_CODE] = "documentation stands on a line of its own",
        [ERR_MODULE_DOC_BELOW] = "`//!` stands at the top of a file, above everything else",
        [ERR_UNTERMINATED_CHAR] = "the character literal is not closed on its line",
        [ERR_NOT_ONE_CHAR] = "a character literal holds exactly one character",
        [ERR_UNKNOWN_ESCAPE] = "no escape has this name",
        [ERR_INVALID_ESCAPE] = "the escape is cut short or names no character",
        [ERR_NO_DIGITS] = "the number has no digit",
        [ERR_INVALID_DIGIT] = "the number's base has no such digit",
        [ERR_MISPLACED_UNDERSCORE] =
            "an underscore in a number stands between two digits or before the suffix",
        [ERR_SUFFIX_WITHOUT_UNDERSCORE] = "a number's suffix follows an underscore, as `5_u8`",
        [ERR_UNKNOWN_SUFFIX] = "the suffix names no number type",
        [ERR_INT_SUFFIX_ON_FLOAT] =
            "an integer type cannot follow a number with a point or an exponent",
        [ERR_FLOAT_SUFFIX_ON_PREFIXED] = "a float type cannot follow a number with a base prefix",
        [ERR_UNMARKABLE] = "an attribute, `local`, `pub` or `export` cannot stand before this",
        [ERR_WHEN_TWICE] = "one condition stands before an item: `@when(test && options.audio)`",
        [ERR_WHEN_PLACE] = "a condition stands before an item that has a name, or an `impl`",
        [ERR_VARIADIC_NOT_LAST] = "`...` is the last parameter",
        [ERR_WORD_ORDER] = "the words before `fn` stand in one order: `pub async unsafe extern fn`",
        [ERR_PUB_OF_OTHER] = ("`pub` takes nothing: `local` is seen in the module above and all "
                              "under it, `pub` in its package, and `export` in every one"),
        [ERR_TEST_NAME] = ("a test is named by a text of one line, which is not empty and has no "
                           "`${}` and no `\\`"),
        [ERR_BENCH_NAME] = ("a bench is named by a text of one line, which is not empty and has no "
                            "`${}` and no `\\`"),
        [ERR_LIBRARY_NAME] =
            ("a library is named by a text of one line, which is not empty and has "
             "no `${}` and no `\\`"),
        [ERR_UNCLOSED] = "nothing closes this `{`",
        [ERR_ITEM_IN_BODY] = "an item cannot stand inside a body",
        [ERR_VARIANT_IN_BRACES] =
            "the fields of a variant stand in parentheses, as `Circle(r: f32)`",
        [ERR_LET_CONDITION] = "a condition tests a pattern by `is`, as `if find(id) is Some(p)`",
        [ERR_COMPTIME_MATCH_IN_LIST] =
            ("a `comptime match` stands in no list: as an argument it is "
             "written in parentheses, `f((comptime match x { … }))`"),
        [ERR_COMPTIME_IN_PICKED_ARMS] =
            "the arms of a `comptime match` are written out, with no `comptime` among them",
        [ERR_FROM_IN_PARENS] =
            "one name after `from` stands alone, and several in parentheses, as `from (a, b)`",
        [ERR_GENERIC_EFFECT] = ("an effect takes no generic parameters, as its name alone stands "
                                "for what implements it"),
        [ERR_COMPTIME_FN] =
            "any function may run as the program is compiled, so `comptime` stands before none",
        [ERR_COMPTIME_PARAM] =
            "a parameter for compile time stands in `< >`, as in `fn f<N: usize>()`",
        [ERR_COMPTIME_IN_ANGLES] =
            "what stands in `< >` is known as the program is compiled, so it takes no `comptime`",
        [ERR_TYPES_IN_BRACKETS] = "types stand in `< >`, as `Vec<u8>`: in `[ ]` stands one index",
        [ERR_EMPTY_EFFECTS] = "`{}` with no effect in it is left out",
        [ERR_EMPTY_TYPES] = "`<>` with nothing in it is left out",
        [ERR_EMPTY_FIELDS] = "a variant with no fields is written with no `()`",
        [ERR_COMMA_IN_PARENS] =
            "one value in parentheses takes no comma, and a tuple names its fields, as `(x: 1)`",
        [ERR_IMPL_OF_EFFECT] = "an effect stands alone, as `{Out}`, or after `dyn`",
        [ERR_AWAIT_OF_NO_CALL] =
            "`.await()` stands right after the call it waits for, as `fetch(url).await()`",
        [ERR_CHAINED_COMPARISON] = "comparisons do not chain: put one of them in parentheses",
        [ERR_LET_MUT] = "a variable is declared by `mut` alone, as `mut n = 1`",
        [ERR_VARIANT_FIRST] =
            ("a line that starts with `.` goes on with the one before, so no statement starts with "
             "one: a variant there is written with its enum, as `Shape.Circle`"),
        [ERR_NAME_WITHOUT_WORD] =
            "a new name takes a `let` or a `mut`, before it or before the brackets around it",
        [ERR_SECOND_WORD] =
            ("this name has its `let` or `mut` already, before the brackets: where only some "
             "change, each name takes its own and the brackets none"),
        [ERR_ARM_GOES_ON] =
            "an arm ends with a `,`: with none, a line below that starts with `.` goes on with it",
        [ERR_CHAINED_RANGE] = "ranges do not chain: put one of them in parentheses",
        [ERR_MINUS_BEFORE_NUMBER] = ("a `-` before a number that something follows takes "
                                     "parentheses: `(-2.5).floor()` or `-(2.5.floor())`"),
        [ERR_ASSIGNMENT_AS_VALUE] =
            "an assignment gives no value: it is a statement, or all that an arm or a closure does",
        [ERR_STATED_BEFORE_ARGUMENT] =
            "an associated type is stated after the arguments, as in `Trait<i32, Item = u8>`",
        [ERR_AFTER_BLOCK] =
            ("nothing goes on after the `}` of an expression: put the expression in "
             "parentheses, or give it a name"),
        [ERR_LONG_FALLBACK] =
            "a fallback with an operator takes parentheses: `(x else a) || b` or `x else (a || b)`",
        [ERR_BLOCK_AS_ARM] = "one expression after `=>` takes no braces, as `.Red => return None`",
        [ERR_NOT_BEFORE_COMPARISON] =
            "a `!` before a comparison takes parentheses: `!(a == b)` or `(!a) == b`",
        [ERR_OPERATOR_TWICE] =
            "`--` and `!!` are no operators, and two that undo each other say nothing",
        [ERR_NEEDLESS_PARENS] = "these parentheses hold nothing apart: leave them out",
        [ERR_WHILE_TRUE] = "a loop with no condition is `loop { … }`",
        [ERR_UNIT_RESULT] = "a function that returns nothing has no `-> ()`",
        [ERR_ONE_IN_BRACES] = "one name is used with no braces, as `use core.deque.Deque`",
        [ERR_LEADING_ZERO] =
            "a number starts with no `0` before its digits: one in base 8 is `0o17`",
        [ERR_EXPONENT_FORM] = "an exponent is written `1e5` or `1e-5`",
        [ERR_TOO_DEEP] = "nested deeper than 256 levels",
        [ERR_TOO_LONG] = "a chain of more than 16384 links",
    };
    if (problem.error == ERR_HIDDEN) {
        size_t at = problem.span.start;
        const uint32_t code = scalar(s->file.text.data, &at);
        write_string(out, "U+");
        hex_code(out, code);
        if (code == '\r') {
            write_string(out, " is a carriage return with no line end after it");
        } else if (code == 0xfeff) {
            write_string(out, " is invisible");
        } else if (direction(code)) {
            write_string(out, " is invisible and turns the text after it around");
        } else {
            write_string(out, " is a control character");
        }
    } else if (problem.error == ERR_INVALID_CHARACTER) {
        size_t at = problem.span.start;
        const uint32_t code = scalar(s->file.text.data, &at);
        write_string(out, "no token starts with ");
        if (hidden(code) || (!white_space(code) && cells(code))) {
            write_string(out, "this character");
        } else {
            write_string(out, "U+");
            hex_code(out, code);
            write_string(out,
                         white_space(code) ? ", which looks like a space" : ", which has no width");
        }
    } else if (problem.error == ERR_EXPECTED) {
        write_string(out, "expected ");
        switch (problem.expected) {
        case EXPECT_TOKEN:
            describe(out, problem.want);
            break;
        case EXPECT_COMMA_OR:
            write_string(out, "`,` or ");
            describe(out, problem.want);
            break;
        case EXPECT_ITEM:
            write_string(out, "an item");
            break;
        case EXPECT_EXPRESSION:
            write_string(out, "an expression");
            break;
        case EXPECT_FILE_END:
            write_string(out, "the end of the file");
            break;
        case EXPECT_LINE_END:
            write_string(out, "the end of the line");
            break;
        }
        write_string(out, ", found ");
        describe(out, problem.found);
    } else {
        write_string(out, messages[problem.error]);
    }
}

// By where they are, then the errors before the warnings, then by what they tell: no error hangs on
// which of two at one place was found first.
static int by_place(const void *a, const void *b) {
    const Problem *x = a, *y = b;
    if (x->place != y->place) {
        return x->place == AT_FILE ? -1 : 1;
    }
    if (x->span.start != y->span.start) {
        return x->span.start < y->span.start ? -1 : 1;
    }
    if (x->span.end != y->span.end) {
        return x->span.end < y->span.end ? -1 : 1;
    }
    if (x->warning != y->warning) {
        return x->warning ? 1 : -1;
    }
    const int told = strcmp(x->text, y->text);
    return told ? told : (x->order > y->order) - (x->order < y->order);
}

static bool repeated(const Problem *first, const Problem *issue) {
    for (const Problem *other = issue; other != first;) {
        --other;
        if (other->place != issue->place || other->span.start != issue->span.start ||
            other->span.end != issue->span.end) {
            break;
        }
        if (!strcmp(issue->text, other->text)) {
            return true;
        }
    }
    return false;
}

void report(Syntax *s, Buffer *out) {
    if (!s->problem_count) {
        return;
    }
    for (size_t i = 0; i < s->problem_count; i++) {
        if (!s->problems[i].text) {
            Buffer text = {.arena = s->arena};
            message(s, s->problems[i], &text);
            repeat(&text, 0, 1);
            s->problems[i].text = text.data;
        }
    }
    qsort(s->problems, s->problem_count, sizeof(Problem), by_place);
    for (size_t i = 0; i < s->problem_count; i++) {
        const Problem *issue = &s->problems[i];
        if (repeated(s->problems, issue)) {
            continue;
        }
        const Text text = {.data = issue->text, .length = strlen(issue->text)};
        if (issue->place == AT_FILE) {
            write_path(out, s->file.path);
            write_string(out, issue->warning ? ": warning: " : ": error: ");
            append_visible(out, text, TAB);
            repeat(out, '\n', 1);
            for (const char *line = issue->lines; line && *line;) {
                const size_t length = strcspn(line, "\n");
                write_string(out, TAB);
                append_visible(out, (Text){.data = line, .length = length}, TAB);
                repeat(out, '\n', 1);
                line += length + 1;
            }
        } else {
            render(&s->file, issue->span, issue->warning ? "warning" : "error", text, out);
        }
        if (issue->note) {
            const Text note = {.data = issue->note, .length = strlen(issue->note)};
            render(issue->note_file, issue->note_span, "note", note, out);
        }
        for (size_t j = 0; j < issue->note_count; j++) {
            const Note next = issue->more_notes[j];
            if (next.file) {
                render(next.file, next.span, "note",
                       (Text){.data = next.text, .length = strlen(next.text)}, out);
            } else {
                write_string(out, "note: ");
                append_visible(out, (Text){.data = next.text, .length = strlen(next.text)}, TAB);
                repeat(out, '\n', 1);
            }
        }
    }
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
