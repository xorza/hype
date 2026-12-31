#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool c_field(Type type);
// Whether `type` is one that C has, as it is told of at `at` where it is not. One that is unknown
// is told of already.
bool external_type(Checker *c, const Node *at, Type type);
// As `signature`, for one that calls nothing.
void read_signature(Checked *checked, Function *f);

bool c_pointer(Type type);
Checker signature_context(Checked *checked, Function *f);
void function_bounds(Checker *c, Function *f);
