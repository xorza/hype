#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// The literal `n`, which has no substitution.
Expr *plain_text(Checker *c, const Node *n);
Expr *check_string(Checker *c, const Node *n, Type want);
bool lower_show(Checked *checked, Mir *mir, Instruction *call);
