#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool c_field(Type type);
void external_type(Checker *c, const Node *at, Type type);
// As `signature`, for one that calls nothing.
void read_signature(Checked *checked, Function *f);

bool c_pointer(Type type);
Checker signature_context(Checked *checked, Function *f);
void function_bounds(Checker *c, Function *f);
