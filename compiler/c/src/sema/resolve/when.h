#pragma once
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

void read_conditions(Checked *checked);
bool require_unconditional(Module *m, const Token *at);
void compute_conditions(Checker *c);
bool test_present(const Function *test);
void check_available(Module *from, const Token *at, const Module *owner, const Node *item);
const BuildCondition *known_at(const Module *m, const Token *at);
void assume(Module *m, const Node *body, const BuildCondition *known);
