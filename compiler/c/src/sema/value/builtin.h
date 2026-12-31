#pragma once
#include <stddef.h>

typedef enum {
    EXACT,
    FITS,
    WRAPPING,
    WRAP_ADD,
    WRAP_SUB,
    WRAP_MUL,
    COUNT_ONES,
    LEADING_ZEROS,
    TRAILING_ZEROS,
    SQUARE_ROOT,
    FLOOR,
    CEIL,
    TRUNC,
    MUL_ADD,
    BUILTIN_COUNT
} Builtin;

const char *builtin_name(Builtin op);
size_t method_arity(Builtin op);
