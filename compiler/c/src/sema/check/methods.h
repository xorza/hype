#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

void missing_body(Syntax *syntax, const Node *n);
void collect_functions(Checker *c);
// Holds the functions of blocks that are wrong to what any is held to, as the bodies of others are
// read.
void check_lone_functions(Checked *checked);
// The same of one of a generic function, of which a program has so many at most.
void enqueue_instance(Checked *checked, Function *f);
Function *method_named(const Checked *checked, Type type, const char *name);
