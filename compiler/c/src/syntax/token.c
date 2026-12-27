#include "token.h"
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
    [T_USES] = "uses",
    [T_WHILE] = "while",
    [T_WITH] = "with",
    [T_ELLIPSIS] = "...",
    [T_INCLUSIVE] = "..=",
    [T_SHL_EQ] = "<<=",
    [T_SHR_EQ] = ">>=",
    [T_DOTS] = "..",
    [T_FAT_ARROW] = "=>",
    [T_ARROW] = "->",
    [T_EQ_EQ] = "==",
    [T_NE] = "!=",
    [T_LE] = "<=",
    [T_GE] = ">=",
    [T_PLUS_EQ] = "+=",
    [T_MINUS_EQ] = "-=",
    [T_STAR_EQ] = "*=",
    [T_SLASH_EQ] = "/=",
    [T_PERCENT_EQ] = "%=",
    [T_AND] = "&&",
    [T_AMP_EQ] = "&=",
    [T_OR] = "||",
    [T_PIPE_EQ] = "|=",
    [T_CARET_EQ] = "^=",
    [T_SHL] = "<<",
    [T_SHR] = ">>",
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
    [T_DOT] = ".",
    [T_EQ] = "=",
    [T_BANG] = "!",
    [T_LT] = "<",
    [T_GT] = ">",
    [T_PLUS] = "+",
    [T_MINUS] = "-",
    [T_STAR] = "*",
    [T_SLASH] = "/",
    [T_PERCENT] = "%",
    [T_AMP] = "&",
    [T_PIPE] = "|",
    [T_CARET] = "^",
};

Text span_text(const Syntax *s, Span span) {
    return (Text){s->file.text.data + span.start, span.end - span.start};
}
Text spelling(const Syntax *s, const Token *token) {
    return span_text(s, token->span);
}
const char *token_text(const Syntax *s, const Token *token) {
    return copy_text(s->arena, spelling(s, token));
}

Kind keyword(Text word) {
    for (Kind i = T_BLANK; i <= T_WITH; ++i) {
        if (symbols[i][0] == word.data[0] && equals(word, symbols[i])) {
            return i;
        }
    }
    return T_IDENT;
}

Kind punctuation(Text rest, size_t *length) {
    for (Kind i = T_ELLIPSIS; i <= T_CARET; ++i) {
        if (symbols[i][0] != rest.data[0]) {
            continue;
        }
        const size_t n = strlen(symbols[i]);
        if (n <= rest.length && memcmp(rest.data, symbols[i], n) == 0) {
            *length = n;
            return i;
        }
    }
    *length = 1;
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
    if (!problem.warning.length) {
        s->error_count++;
    }
    problem.order = s->problem_count;
    s->problems[s->problem_count++] = problem;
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
        [ERR_UNMARKABLE] = "an attribute, `pub` or `export` cannot stand before this",
        [ERR_WHEN_TWICE] = "one condition stands before an item: `@when(test && options.audio)`",
        [ERR_WHEN_PLACE] = "a condition stands before an item that has a name, or an `impl`",
        [ERR_VARIADIC_NOT_LAST] = "`...` is the last parameter",
        [ERR_WORD_ORDER] = "the words before `fn` stand in one order: `pub async unsafe extern fn`",
        [ERR_PUB_OF_OTHER] = ("`pub` takes `parent` alone, as `pub(parent)`: `pub` is seen in its "
                              "package, and `export` in every one"),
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
        [ERR_EMPTY_BRACKETS] = "`[]` with nothing in it is left out",
        [ERR_EMPTY_FIELDS] = "a variant with no fields is written with no `()`",
        [ERR_COMMA_IN_PARENS] =
            "one value in parentheses takes no comma, and a tuple names its fields, as `(x: 1)`",
        [ERR_IMPL_OF_EFFECT] = "an effect stands alone, as `uses Out`, or after `dyn`",
        [ERR_AWAIT_OF_NO_CALL] =
            "`.await()` stands right after the call it waits for, as `fetch(url).await()`",
        [ERR_CHAINED_COMPARISON] = "comparisons do not chain: put one of them in parentheses",
        [ERR_LET_MUT] = "a variable is declared by `mut` alone, as `mut n = 1`",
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
            "an associated type is stated after the arguments, as in `Trait[i32, Item = u8]`",
        [ERR_AFTER_BLOCK] =
            ("nothing goes on after the `}` of an expression: put the expression in "
             "parentheses, or give it a name"),
        [ERR_LONG_FALLBACK] =
            "a fallback with an operator takes parentheses: `(x else a) || b` or `x else (a || b)`",
        [ERR_NOT_BEFORE_COMPARISON] =
            "a `!` before a comparison takes parentheses: `!(a == b)` or `(!a) == b`",
        [ERR_OPERATOR_TWICE] =
            "`--` and `!!` are no operators, and two that undo each other say nothing",
        [ERR_NEEDLESS_PARENS] = "these parentheses hold nothing apart: leave them out",
        [ERR_WHILE_TRUE] = "a loop with no condition is `loop { … }`",
        [ERR_UNIT_RESULT] = "a function that returns nothing has no `-> ()`",
        [ERR_ONE_IN_BRACES] = "one name is used with no braces, as `use core.vec.Vec`",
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
        case EXPECT_KEY:
            write_string(out, "a key");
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

static int by_place(const void *a, const void *b) {
    const Span x = ((const Problem *)a)->span, y = ((const Problem *)b)->span;
    if (x.start != y.start) {
        return x.start < y.start ? -1 : 1;
    }
    if (x.end == y.end) {
        const bool late = ((const Problem *)a)->after_inference;
        if (late != ((const Problem *)b)->after_inference) {
            return late ? 1 : -1;
        }
        const size_t i = ((const Problem *)a)->order, j = ((const Problem *)b)->order;
        return (i > j) - (i < j);
    }
    return (x.end > y.end) - (x.end < y.end);
}

static bool repeated(const Problem *first, const Problem *issue) {
    for (const Problem *other = issue; other != first;) {
        --other;
        if (other->span.start != issue->span.start || other->span.end != issue->span.end) {
            break;
        }
        if (other->place != issue->place) {
            continue;
        }
        if (issue->text && other->text && !strcmp(issue->text, other->text)) {
            return true;
        }
        if (issue->warning.length && issue->warning.length == other->warning.length &&
            !memcmp(issue->warning.data, other->warning.data, issue->warning.length)) {
            return true;
        }
    }
    return false;
}

void report(Syntax *s, Buffer *out) {
    if (!s->problem_count) {
        return;
    }
    qsort(s->problems, s->problem_count, sizeof(Problem), by_place);
    Buffer text = {.arena = s->arena};
    for (size_t i = 0; i < s->problem_count; i++) {
        const Problem *issue = &s->problems[i];
        if (repeated(s->problems, issue)) {
            continue;
        }
        text.length = 0;
        if (s->problems[i].warning.length) {
            append(&text, s->problems[i].warning);
        } else if (s->problems[i].text) {
            write_string(&text, s->problems[i].text);
        } else {
            message(s, s->problems[i], &text);
        }
        if (issue->place == AT_FILE) {
            write_path(out, s->file.path);
            write_string(out, issue->warning.length ? ": warning: " : ": error: ");
            append_visible(out, (Text){text.data, text.length}, TAB);
            repeat(out, '\n', 1);
        } else {
            render(&s->file, issue->span, issue->warning.length ? "warning" : "error",
                   (Text){text.data, text.length}, out);
        }
        if (issue->note) {
            const Text note = {issue->note, strlen(issue->note)};
            render(issue->note_file, issue->note_span, "note", note, out);
        }
        for (size_t j = 0; j < issue->note_count; j++) {
            const Note next = issue->more_notes[j];
            if (next.file) {
                render(next.file, next.span, "note", (Text){next.text, strlen(next.text)}, out);
            } else {
                write_string(out, "note: ");
                append_visible(out, (Text){next.text, strlen(next.text)}, TAB);
                repeat(out, '\n', 1);
            }
        }
    }
}
