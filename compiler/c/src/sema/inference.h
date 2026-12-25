#pragma once
#include "check.h"

Type number_variable(Checker *c, const Node *n, Type type);
bool infer_missing(Checker *c, const Node *n, Generics args);
Argument resolve_value(Argument arg);
Variable *open_argument(Generics args);
Type resolve_type(Arena *arena, Type type);
bool could_be(Type expected, Type found);
bool equate(Type left, Type right);
void abandon_inference(Type type);
void settle_numbers(Checker *c, const Variable *mark);
void settle_body(Checker *c);
