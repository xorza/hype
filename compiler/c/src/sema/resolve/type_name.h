#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

bool type_name(const Item *item);
bool starts_type(Checker *c, const Node *n);
bool declared_before(const Item *a, const Item *b);
Type named_type(Checker *c, const Item *item, const Node *at);
// As `named_type`, where its variants, its functions or a value of it are named by it: another type
// is reported.
Type named_owner(Checker *c, const Item *item, const Node *at);
