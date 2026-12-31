#pragma once
#include "expect.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool is_effect(const Trait *trait);
bool operation(const Function *f);
void check_default(Checker *c, Implementation *impl);
// The set of effects that `use` names, if it is one.
const Item *set_named(const Module *module, const Node *use);
// How many effects `uses` names at most, those of a set each.
size_t effects_named(const Module *module, const Node *uses);
void read_effect_set(Checker *c, const Item *item);
void read_effects(Checker *c, Function *f);
void read_impl_effects(Checker *c, Implementation *impl);
void no_impl_effects(Checker *c, const Node *impl);
bool names_effect(const Effects *effects, const Trait *effect);
void effect_parameters(Checker *c, Function *f);
bool pass_effects(Checker *c, const Node *n, const Function *f, Generics g, Expr **tail);
Expr *effect_value(Checker *c, const Node *at, Trait *trait);
Expr *effect_receiver(Checker *c, const Node *n, Function *f);
bool hold_operation(Checker *c, const Node *n, const Function *f, bool said);
void hold_to_named(Checker *c, const Node *call, const Asked *around, const Expr *value);
Expr *with_effect(Checker *c, const Node *n, Type want, Expect expect);
