#pragma once
#include "sema/resolve/checker.h"
#include "source/source.h"
#include "syntax/node.h"

// What several rules say, each in one sentence.
void not_a_type(Checker *c, const Node *n);
void not_a_value(Checker *c, const Node *n);
void not_a_function(Checker *c, const Node *n);
void takes_no_arguments(Checker *c, const Node *n);
void no_comptime_value(Checker *c, const Node *n, const char *name);
void no_field_name(Checker *c, const Node *n);
void field_missing(Checker *c, const Node *n, const char *name);
void type_named_in_body(Checker *c, Span at);
void unsafe_impl_of_safe(Checker *c, const Node *n);
void impl_of_tuple(Checker *c, const Node *n);
