#pragma once
#include <stdbool.h>

// The last three are of a place whose type is told of as wrong, or that is not known: nothing holds
// the value to one. As the value is still given there, or returned, one not copyable is told of.
typedef enum {
    GIVEN,
    PLACE,
    RETURNED,
    DISCARD,
    INVALID_HINT,
    INVALID_GIVEN,
    INVALID_RETURNED
} Expect;
static inline bool invalid_place(Expect expect) {
    return expect >= INVALID_HINT;
}
