#pragma once
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// The function `f`, which `stage` starts, named at `n` where a value is: what a pipeline is made
// of. Its type says those of its root, of what goes from corners to pixels, of its colors and of
// what it is to have set, `()` where that is nothing.
Expr *shader_value(Checker *c, const Node *n, Function *f, ShaderStage stage);
// The type of the value that the function `f`, an instance or not, is where `stage` starts it.
Type shader_type(Checker *c, const Function *f, ShaderStage stage);
// What starts the function that a value of the type `type`, one of those, is.
ShaderStage stage_of_shader(Type type);
