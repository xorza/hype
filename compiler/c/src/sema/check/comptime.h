#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// Notes that the body being checked, where it is of the value being computed, calls `f`.
void note_callee(const Checked *checked, Arena *arena, Function *f);
// Whether the types of `g`, the arguments of an instance that the value of `c` runs, are right. It
// may run one before their declarations are read, which are read then.
bool prepare_arguments(Checker *c, Generics g);
bool standalone_constant(const Function *f);
Expr *constant_instance(Checker *c, const Node *n, Function *f, Generics g);
void declare_defaults(Checker *c, Record *record);
void collect_defaults(Checked *checked, Record *record);
const Item *qualified_constant(Checker *c, const Node *n);
// The value of the constant that `n` names after the dot of a type or an effect: `NULL` where none
// of these stands there.
Expr *associated_value(Checker *c, const Node *n);
Expr *local_constant(Checker *c, const Node *n);
Expr *local_check(Checker *c, const Node *n);

void check_value(Checker *c);
bool body_holds(Checker *c, const Record *record);
