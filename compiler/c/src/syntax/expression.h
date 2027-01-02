#pragma once
#include "syntax/node.h"
#include "syntax/parser.h"

bool same_power(Tag a, Tag b);
Node *statement(Parser *p);
Node *expression(Parser *p);
Node *ty(Parser *p);
void refuse_unit(Parser *p, const Node *ret);
Node *postfix(Parser *p);
// The name of a field, where it is declared or given a value.
Node *member_name(Parser *p);
bool at_made_name(const Parser *p);
Node *pieced_name(Parser *p);
Node *string_literal(Parser *p);
Node *block(Parser *p);
Node *comptime(Parser *p, Body body);
