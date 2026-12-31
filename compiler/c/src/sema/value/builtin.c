#include "builtin.h"

const char *builtin_name(Builtin op) {
    static const char *const names[BUILTIN_COUNT] = {[EXACT] = "Exact",
                                                     [FITS] = "Fits",
                                                     [WRAPPING] = "Wrapping",
                                                     [WRAP_ADD] = "AddWrapping",
                                                     [WRAP_SUB] = "SubWrapping",
                                                     [WRAP_MUL] = "MulWrapping",
                                                     [COUNT_ONES] = "CountOnes",
                                                     [LEADING_ZEROS] = "LeadingZeros",
                                                     [TRAILING_ZEROS] = "TrailingZeros",
                                                     [SQUARE_ROOT] = "Sqrt",
                                                     [FLOOR] = "Floor",
                                                     [CEIL] = "Ceil",
                                                     [TRUNC] = "Trunc",
                                                     [MUL_ADD] = "MulAdd"};
    return names[op];
}

size_t method_arity(Builtin op) {
    if (op == MUL_ADD) {
        return 2;
    }
    return op >= WRAP_ADD && op <= WRAP_MUL ? 1 : 0;
}
