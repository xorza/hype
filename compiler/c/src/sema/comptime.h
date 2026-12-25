#pragma once
#include "check.h"

Expr *keep_result(Checker *c, const unsigned char *bytes);
bool type_name(const Item *item);
bool starts_type(Checker *c, const Node *n);
Type named_type(Checker *c, const Item *item, const Node *at);
const Item *constant_item(Checker *c, const Node *n);
void collect_constant(Checked *checked, const Item *item);
void compute_item(Checker *c, const Item *item, const Node *at);
Expr *computed(Checker *c, Constant *constant, const Node *at);
Expr *local_constant(Checker *c, const Node *n);
