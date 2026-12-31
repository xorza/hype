#pragma once
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool pass_effects(Checker *c, const Node *n, const Function *f, Generics g, Expr **tail);
Expr *effect_value(Checker *c, const Node *at, Trait *trait);
Expr *effect_receiver(Checker *c, const Node *n, Function *f);
bool hold_operation(Checker *c, const Node *n, const Function *f, bool said);
void hold_to_named(Checker *c, const Node *call, const Asked *around, const Expr *value);
Expr *with_effect(Checker *c, const Node *n, Type want, Expect expect);
