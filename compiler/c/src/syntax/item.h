#pragma once
#include "syntax/node.h"
#include "syntax/parser.h"

bool at_item(const Parser *p);
bool at_constant(const Parser *p);
Node *item(Parser *p);
// The braces of a block, and the items in them.
Node *item_body(Parser *p);
Node *parse_local_constant(Parser *p);
Node *param(Parser *p);
Node *member(Parser *p);
Node *borrowed(Parser *p, const Node *ret);
// `{Fs, dyn Net}` before the parameters of a function, or nothing.
bool at_effects(const Parser *p);
Node *effects(Parser *p);
Node *marks(Parser *p);
Node *module_when(Parser *p);
