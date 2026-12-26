#pragma once
#include "traits.h"

bool is_effect(const Trait *trait);
bool operation(const Function *f);
void check_default(Checker *c, Implementation *impl);
void read_effects(Checker *c, Function *f);
void effect_parameters(Checker *c, Function *f);
bool pass_effects(Checker *c, const Node *n, const Function *f, Generics g, Expr **tail);
void no_reference(Checker *c, const Node *at, const Trait *trait);
Expr *effect_value(Checker *c, const Node *at, Trait *trait);
Expr *effect_receiver(Checker *c, const Node *n, Function *f);
bool hold_effect(Checker *c, const Node *n, const Function *callee, Trait *effect);
Expr *with_effect(Checker *c, const Node *n, Type want, Expect expect);
