#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/literal.h"
#include "syntax/node.h"

void finish_number(Checker *c, Expr *expr);
Expr *number_literal(Checker *c, const Node *n, Expect expect, Sign sign);
