#pragma once
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// Whether the trait has a `dyn`, once that states what it has to.
bool has_dyn(Checker *c, const Trait *trait);
Type dynamic_type(Checker *c, const Node *n, TypeKind outer);
bool check_erasure(Checker *c, const Node *n, Type target, Type owner);
Expr *erase_reference(Checker *c, const Node *n, Type want, Expr *value);
