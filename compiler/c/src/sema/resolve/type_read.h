#pragma once
#include "checker.h"
#include "sema/program/ty.h"
#include "syntax/node.h"

Type type_expression(Checker *c, const Node *n);
Type read_type(Checker *c, const Node *n);

Type read_array(Checker *c, const Node *n);
