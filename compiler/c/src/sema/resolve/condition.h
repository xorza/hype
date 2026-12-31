#pragma once
#include "base/arena.h"
#include "checker.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "syntax/node.h"
#include "target/platform.h"

bool condition_operand(const Node *site, const Node *name);
const BuildCondition *test_condition(Module *m, Tag kind);
const char *os_variant(Os os);
const char *arch_variant(Arch arch);
BuildFacts condition(const Checker *c, const Node *n);
BuildFacts arm_facts(const Checker *c, const Node *values, const Node *patterns);
const BuildCondition *both(Module *m, const BuildCondition *left, const BuildCondition *right);
bool implies(const BuildCondition *known, const BuildCondition *needed);
const char *condition_text(Arena *arena, const BuildCondition *term);
