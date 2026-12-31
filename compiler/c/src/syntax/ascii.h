#pragma once
#include <stdbool.h>

static inline bool digit(char c) {
    return c >= '0' && c <= '9';
}
static inline bool alpha(char c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}
// Whether a name holds it.
static inline bool word(char c) {
    return alpha(c) || digit(c) || c == '_';
}
// What it stands for as a digit of the largest base, 16 where it is none.
static inline unsigned digit_value(char c) {
    if (digit(c)) {
        return (unsigned)(c - '0');
    }
    if (c >= 'a' && c <= 'f') {
        return (unsigned)(c - 'a') + 10;
    }
    if (c >= 'A' && c <= 'F') {
        return (unsigned)(c - 'A') + 10;
    }
    return 16;
}
