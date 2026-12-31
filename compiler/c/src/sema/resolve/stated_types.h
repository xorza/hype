#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/types/stated.h"
#include "syntax/node.h"
#include "syntax/token.h"

void stated_elsewhere(Checker *c, const Node *n);
// Has `bound` state what the brackets of `n` do, in the order of the declarations.
bool read_stated(Checker *c, const Node *n, Bound *bound);
// `problem` with the text that says so, and what tells the two types apart.
Problem stating_other(Checker *c, Problem problem, const StatedOther *other);
// Holds what the brackets of `n` state of `object` to what its trait says of each.
void hold_stated(Checker *c, const Node *n, Type object);
// Holds what `bound`, one of `of`, states to what its trait and the bounds beside it say of each.
void hold_stated_bound(Checker *c, const Bound *bound, const Parameter *of);
void check_stated_uses(Checker *c);
