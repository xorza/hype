#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/literal.h"
#include "sema/value/builtin.h"
#include "source/text.h"
#include "syntax/node.h"

void finish_number(Checker *c, Expr *expr);
Expr *number_literal(Checker *c, const Node *n, Expect expect, Sign sign);
Expr *number_conversion(Checker *c, const Node *n, const Node *base, Type to, Builtin op);
// The conversion `T.name(x)` of a number type `T`, or `BUILTIN_COUNT` where that is none.
Builtin conversion_named(Text name);
