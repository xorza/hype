#pragma once
#include "sema/drive/check.h"

// How a declaration is read.
typedef struct {
    // Who sees it, by which what it names is judged.
    Tag exposure;
    // A header of an `impl` or a bound names no value and no associated type.
    bool is_header;
    // Whether what holds the type needs no size of it.
    bool indirect;
} Reading;
// What reads a declaration of `module`, whose parameters are `generics`.
Checker item_context(Checked *checked, Module *module, Generics generics, Reading reading);
