#include "number_text.h"
#include "ascii.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax_error.h"

bool int_suffix(Text suffix) {
    if (equals(suffix, "isize") || equals(suffix, "usize")) {
        return true;
    }
    if (suffix.length < 2 || suffix.length > 3 ||
        (suffix.data[0] != 'i' && suffix.data[0] != 'u') || suffix.data[1] == '0') {
        return false;
    }
    unsigned bits = 0;
    for (size_t i = 1; i < suffix.length; i++) {
        if (!digit(suffix.data[i])) {
            return false;
        }
        bits = bits * 10 + digit_value(suffix.data[i]);
    }
    return bits <= 64;
}

static char byte(Text text, size_t at) {
    return at < text.length ? text.data[at] : 0;
}
// Whether an `e` that digits follow is at `at`.
static bool exponent_at(Text text, size_t at) {
    if (byte(text, at) != 'e' && byte(text, at) != 'E') {
        return false;
    }
    const char sign = byte(text, at + 1);
    return digit(byte(text, at + (sign == '+' || sign == '-' ? 2 : 1)));
}
// What is wrong with a suffix by itself.
static bool suffix_wrong(const NumberText *number, Text suffix, SyntaxError *error) {
    if (int_suffix(suffix)) {
        *error = ERR_INT_SUFFIX_ON_FLOAT;
        return number->is_float;
    }
    if (equals(suffix, "f16") || equals(suffix, "f32") || equals(suffix, "f64")) {
        *error = ERR_FLOAT_SUFFIX_ON_PREFIXED;
        return number->radix != 10;
    }
    *error = ERR_UNKNOWN_SUFFIX;
    return true;
}
static void wrong(NumberText *number, SyntaxError error, size_t start, size_t end) {
    number->is_wrong = true;
    number->error = error;
    number->wrong_at = (Span){.start = (uint32_t)start, .end = (uint32_t)end};
}

NumberText scan_number(Text text) {
    NumberText number = {.radix = 10};
    if (byte(text, 0) == '0') {
        const char mark = byte(text, 1);
        number.radix = mark == 'x' ? 16 : mark == 'o' ? 8 : mark == 'b' ? 2 : 10;
    }
    const unsigned radix = number.radix;
    const size_t start = radix == 10 ? 0 : 2;
    size_t pos = start, whole_end = 0, exponent = SIZE_MAX, stray = SIZE_MAX;
    bool any = false;
    for (;;) {
        const size_t from = pos;
        for (; digit_value(byte(text, pos)) < radix || byte(text, pos) == '_'; ++pos) {
            const char next = byte(text, pos + 1);
            if (byte(text, pos) != '_') {
                any = true;
            } else if (stray == SIZE_MAX &&
                       (pos == from || next == '_' ||
                        (digit_value(next) >= radix && !alpha(next)) ||
                        (radix == 10 && exponent == SIZE_MAX && exponent_at(text, pos + 1)))) {
                stray = pos;
            }
        }
        if (from == start) {
            whole_end = pos;
        }
        if (radix != 10 || exponent != SIZE_MAX) {
            break;
        }
        if (!number.is_float && byte(text, pos) == '.' && digit(byte(text, pos + 1))) {
            ++pos;
        } else if (exponent_at(text, pos)) {
            exponent = pos;
            pos += digit(byte(text, pos + 1)) ? 1 : 2;
        } else {
            break;
        }
        number.is_float = true;
    }
    const size_t rest = pos;
    while (word(byte(text, pos))) {
        ++pos;
    }
    number.length = pos;
    const bool is_apart = rest > start && byte(text, rest - 1) == '_';
    number.digits =
        (Text){.data = text.data + start, .length = rest - start - (is_apart ? 1U : 0U)};
    number.suffix = (Text){.data = text.data + rest, .length = pos - rest};
    SyntaxError of_suffix = ERR_UNKNOWN_SUFFIX;
    if (!any) {
        wrong(&number, ERR_NO_DIGITS, 0, pos);
    } else if (stray != SIZE_MAX) {
        wrong(&number, ERR_MISPLACED_UNDERSCORE, stray, stray + 1);
    } else if (radix == 10 && byte(text, 0) == '0' &&
               whole_end > (byte(text, 1) == '_' ? 2U : 1U)) {
        wrong(&number, ERR_LEADING_ZERO, 0, whole_end);
    } else if (exponent != SIZE_MAX &&
               (byte(text, exponent) == 'E' || byte(text, exponent + 1) == '+')) {
        wrong(&number, ERR_EXPONENT_FORM, exponent, rest);
    } else if (rest != pos && !alpha(byte(text, rest))) {
        wrong(&number, ERR_INVALID_DIGIT, rest, rest + 1);
    } else if (rest != pos && !is_apart) {
        wrong(&number, ERR_SUFFIX_WITHOUT_UNDERSCORE, rest, pos);
    } else if (rest != pos && suffix_wrong(&number, number.suffix, &of_suffix)) {
        wrong(&number, of_suffix, rest, pos);
    }
    return number;
}

bool whole_number(NumberText number, uint64_t limit, uint64_t *value) {
    uint64_t whole = 0;
    for (size_t i = 0; i < number.digits.length; ++i) {
        const char ch = number.digits.data[i];
        if (ch == '_') {
            continue;
        }
        const unsigned digit = digit_value(ch);
        if (digit > limit || whole > (limit - digit) / number.radix) {
            return false;
        }
        whole = whole * number.radix + digit;
    }
    *value = whole;
    return true;
}
