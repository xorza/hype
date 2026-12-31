#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

typedef struct {
    // `WRONG_BEFORE` where it is told that nothing is named after what stands there.
    enum {
        WRONG_BEFORE,
        MODULE_BEFORE,
        TYPE_BEFORE,
        EFFECT_BEFORE,
        TRAIT_BEFORE,
        VALUE_BEFORE
    } kind;
    // Of `TYPE_BEFORE`: of a struct, an enum or an `Array` with its arguments, open where they are
    // left out, or none where what is named after it is no function of it.
    Type type;
    // Of an effect or a trait.
    const Item *item;
} BeforeDot;
// What stands before the dot of `callee`, the function that the call `n` is of. A value is not
// checked.
BeforeDot before_dot(Checker *c, const Node *n, const Node *callee);
// Whether generic arguments are written after the name that the call `n` is by, which takes none.
bool refuse_arguments(Checker *c, const Node *n);
