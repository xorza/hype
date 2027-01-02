#include "syntax_error.h"
#include "base/arena.h"
#include "source/source.h"
#include "source/text.h"
#include "token.h"
#include <stddef.h>
#include <stdint.h>

static void describe(Buffer *out, Kind kind) {
    static const char *const what[] = {
        [T_EOF] = "the end of the file",
        [T_INVALID] = "an unknown character",
        [T_IDENT] = "a name",
        [T_MADE] = "a name",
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
        [T_NAME_OPEN] = "`${` of a name",
        [T_DOC] = "documentation",
        [T_MODULE_DOC] = "documentation",
        [T_NL] = "the end of the line",
    };
    if (kind < T_BLANK) {
        write_string(out, what[kind]);
    } else {
        write_string(out, "`");
        write_string(out, symbol(kind));
        write_string(out, "`");
    }
}

const char *syntax_error(const Syntax *s, SyntaxError error, size_t at) {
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
        [ERR_WORD_ORDER] = ("the words before `fn` stand in one order: `pub comptime async unsafe "
                            "extern fn`, or `pub gpu fn`"),
        [ERR_PUB_OF_OTHER] = ("`pub` takes nothing: `local` is seen in the module above and all "
                              "under it, `pub` in its package, and `export` in every one"),
        [ERR_TEST_NAME] = ("a test is named by a text of one line, which is not empty and has no "
                           "`${}` and no `\\`"),
        [ERR_BENCH_NAME] = ("a bench is named by a text of one line, which is not empty and has no "
                            "`${}` and no `\\`"),
        [ERR_TEST_RESULT] =
            "a test states no result: `?` and `fail` end it with any error that is shown",
        [ERR_BENCH_RESULT] =
            "a bench states no result: `?` and `fail` end it with any error that is shown",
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
        [ERR_BARE_NAME_IN_LOOP] =
            "a name that is put together stands in `${ }`, as `${f.name}: f.type`",
        [ERR_FROM_IN_PARENS] =
            "one name after `from` stands alone, and several in parentheses, as `from (a, b)`",
        [ERR_GENERIC_EFFECT] = ("an effect takes no generic parameters, as its name alone stands "
                                "for what implements it"),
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
    if (error != ERR_HIDDEN && error != ERR_INVALID_CHARACTER) {
        return messages[error];
    }
    Buffer out = {.arena = s->arena};
    const uint32_t code = scalar(s->file.text.data, &at);
    if (error == ERR_HIDDEN) {
        write_string(&out, "U+");
        hex_code(&out, code);
        if (code == '\r') {
            write_string(&out, " is a carriage return with no line end after it");
        } else if (code == 0xfeff) {
            write_string(&out, " is invisible");
        } else if (direction(code)) {
            write_string(&out, " is invisible and turns the text after it around");
        } else {
            write_string(&out, " is a control character");
        }
    } else {
        write_string(&out, "no token starts with ");
        if (hidden(code) || (!white_space(code) && cells(code))) {
            write_string(&out, "this character");
        } else {
            write_string(&out, "U+");
            hex_code(&out, code);
            write_string(&out,
                         white_space(code) ? ", which looks like a space" : ", which has no width");
        }
    }
    repeat(&out, 0, 1);
    return out.data;
}

const char *expected_text(Arena *arena, Expected what, Kind kind, Kind found) {
    Buffer out = {.arena = arena};
    write_string(&out, "expected ");
    switch (what) {
    case EXPECT_TOKEN:
        describe(&out, kind);
        break;
    case EXPECT_COMMA_OR:
        write_string(&out, "`,` or ");
        describe(&out, kind);
        break;
    case EXPECT_ITEM:
        write_string(&out, "an item");
        break;
    case EXPECT_EXPRESSION:
        write_string(&out, "an expression");
        break;
    case EXPECT_FILE_END:
        write_string(&out, "the end of the file");
        break;
    case EXPECT_LINE_END:
        write_string(&out, "the end of the line");
        break;
    }
    write_string(&out, ", found ");
    describe(&out, found);
    repeat(&out, 0, 1);
    return out.data;
}
