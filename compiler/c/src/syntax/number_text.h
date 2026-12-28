#pragma once
#include "source/text.h"

// A number as it is written, by its parts.
typedef struct {
    // With no `0x` before them. A number that is not whole has its point and its exponent among
    // them.
    Text digits;
    // Its type's name, or nothing.
    Text suffix;
    unsigned radix;
} NumberText;

NumberText number_text(Text written);
// Whether the digits are those of a whole number up to `limit`, which is written to `value`.
bool whole_number(NumberText number, uint64_t limit, uint64_t *value);
