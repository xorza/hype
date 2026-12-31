#pragma once
#include "sema/program/checked.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// Checks the body of `master`, which the value being computed calls: whether nothing is wrong with
// it.
bool check_callee(Checked *checked, Function *master);
void compute_item(Checker *c, const Item *item, const Node *at);
