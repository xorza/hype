#pragma once
#include "check.h"

bool infer_missing(Checker *c, const Node *n, Generics args);
Argument resolve_value(Argument arg);
Variable *open_argument(Generics args);
Type resolve_type(Arena *arena, Type type);
bool equate(Type left, Type right);
void settle_body(Checker *c);
