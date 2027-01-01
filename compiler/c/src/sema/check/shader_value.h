#pragma once
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// The function `f`, which a dispatch starts, named at `n` where a value is: what a pipeline is made
// of, of the type of its root.
Expr *shader_value(Checker *c, const Node *n, Function *f);
// The type of the value that the function `f`, an instance or not, is.
Type shader_type(Checker *c, const Function *f);
