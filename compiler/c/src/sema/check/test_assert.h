#pragma once
#include "sema/hir/hir.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include <stddef.h>

// `called`, the call at `n` of `test_assert`, as a build has it: nothing, as none that is made here
// is of the tests. Its condition is checked all the same, and may change nothing of what was there
// before it: one that is wrong in itself, by errors past the first `error_count`, is told of by
// that alone.
Expr *only_in_tests(Checker *c, const Node *n, Expr *called, size_t error_count);
