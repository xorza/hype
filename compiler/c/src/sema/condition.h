#pragma once
#include "check.h"

bool condition_operand(const Node *site, const Node *name);
const BuildCondition *test_condition(Module *m);
const char *os_variant(Os os);
const char *arch_variant(Arch arch);
const Item *path_item(const Module *m, const Node *n);
const BuildCondition *condition(Module *m, const Node *n);
const BuildCondition *arm_condition(Module *m, const Node *values, const Node *patterns);
const BuildCondition *both(Module *m, const BuildCondition *left, const BuildCondition *right);
const BuildCondition *opposite(Module *m, const BuildCondition *term);
bool implies(const BuildCondition *known, const BuildCondition *needed);
const char *condition_text(Arena *arena, const BuildCondition *term);

void read_conditions(Checked *checked);
bool require_unconditional(Module *m, const Token *at);
void compute_conditions(Checker *c);
bool test_present(const Function *test);
void check_available(Module *from, const Token *at, const Module *owner, const Node *item);
const BuildCondition *known_at(const Module *m, const Token *at);
void assume(Module *m, const Node *body, const BuildCondition *known);
