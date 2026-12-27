#pragma once
#include "sema/drive/check.h"

bool field_cycle(const Checked *checked, const Record *record);
bool standalone_constant(const Function *f);
Expr *keep_result(Checker *c);
bool type_name(const Item *item);
bool starts_type(Checker *c, const Node *n);
Type named_type(Checker *c, const Item *item, const Node *at);
const Item *constant_item(Checker *c, const Node *n);
Constant *constant_definition(Checker *c, const Node *n, const Token *id, const char *name);
Expr *constant_instance(Checker *c, const Node *n, Function *f, Generics g);
void declare_defaults(Checker *c, Record *record);
void collect_defaults(Checked *checked, Record *record);
const Item *qualified_constant(Checker *c, const Node *n);
Expr *associated_value(Checker *c, const Node *n);
// Tells that the type `owner` has no constant of the name that `n` gives after its dot.
void no_member_constant(Checker *c, const Node *n, const char *owner);
void collect_constant(Checked *checked, const Item *item);
void compute_item(Checker *c, const Item *item, const Node *at);
Expr *computed(Checker *c, Constant *constant, const Node *at);
Expr *pick_value(Checker *c, const Node *n);
Expr *comptime_expr(Checker *c, const Node *n, Type want, Expect expect);
Expr *local_constant(Checker *c, const Node *n);
