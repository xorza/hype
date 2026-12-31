#pragma once
#include "sema/program/checked.h"
#include "sema/resolve/checker.h"

// What the result of `f` depends on: what `from` names, held to the types by `held_sources`, which
// asks the structs whether they hold a reference.
bool named_sources(Checker *c, Function *f);
bool held_sources(Checker *c, Function *f);
void settle_sources(Checked *checked);
bool several_sources(Checker *c, const Function *f);
