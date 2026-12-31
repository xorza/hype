#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

Lang range_kind(const Node *n);
Expr *range_value(Checker *c, const Node *n, Expect expect);
Expr *for_loop(Checker *c, const Node *n);
