#pragma once
#include "sema/hir/hir.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool reflects(Checker *c, const Node *node);
Type reflected_type(Checker *c, const Node *node);
const Turn *variant_call(Checker *c, const Node *call);
Expr *turns_block(Checker *c, const Node *n, const Node *loop);
Expr *reflected_value(Checker *c, const Node *n);
// `n` with the name that the member before its `( )`, its `< >` or its `.await` puts together in
// the place of the pieces, or `n` itself where that has none. NULL where the name is wrong, which
// is told.
const Node *with_made_name(Checker *c, const Node *n);
Expr *field_by_name(Checker *c, const Node *n, const Node *callee, Expr *value);
Expr *reflected_call(Checker *c, const Node *n, const Node *callee);
