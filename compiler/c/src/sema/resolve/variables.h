#pragma once
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// Arguments that stand together, of which a variable stands for one at least.
struct Inferred {
    Generics args;
    // What leaves them unstated.
    const Node *site;
    Inferred *next;
};

bool infer_missing(Checker *c, const Node *n, Generics args);
void cannot_infer(Checker *c, const Node *site, const char *name);
Variable *new_variable(Checker *c, const Node *n, const char *name);
