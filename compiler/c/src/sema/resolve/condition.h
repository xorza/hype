#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

const BuildCondition *test_condition(Module *m, Tag kind);
BuildFacts condition(const Checker *c, const Node *n);
BuildFacts arm_facts(const Checker *c, const Node *values, const Node *patterns);
const BuildCondition *both(Module *m, const BuildCondition *left, const BuildCondition *right);
const BuildCondition *either(Module *m, const BuildCondition *left, const BuildCondition *right);
bool implies(const BuildCondition *known, const BuildCondition *needed);
const char *condition_text(Arena *arena, const BuildCondition *term);
