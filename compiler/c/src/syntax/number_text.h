#pragma once
#include "source/source.h"
#include "source/text.h"
#include "syntax/syntax_error.h"

// A number as it is written, by its parts.
typedef struct {
    // With no `0x` before them. A number that is not whole has its point and its exponent among
    // them.
    Text digits;
    // Its type's name, or nothing.
    Text suffix;
    unsigned radix;
    bool is_float;
    // How much of the text is the number, with the letters that follow its digits.
    size_t length;
    // The first thing wrong with how it is written, and where in the text.
    bool is_wrong;
    SyntaxError error;
    Span wrong_at;
} NumberText;

// Reads the number that `text` starts with.
NumberText scan_number(Text text);
// Whether the digits are those of a whole number up to `limit`, which is written to `value`.
bool whole_number(NumberText number, uint64_t limit, uint64_t *value);
// Whether `suffix` names an integer type, `u8` or `isize`.
bool int_suffix(Text suffix);
