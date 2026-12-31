#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

void missing_body(Syntax *syntax, const Node *n);
void collect_functions(Checker *c);
void enqueue(Checked *checked, Function *f);
// The same of one of a generic function, of which a program has so many at most.
void enqueue_instance(Checked *checked, Function *f);
Function *associated_item(const Checked *checked, Type type, const char *name);
bool accepts_owner(Checker *c, const Token *id, const Function *f, Type owner, Generics g);
Function *method_named(const Checked *checked, Type type, const char *name);
bool has_receiver(const Function *f);
void check_receiver(Checker *c, Function *f, const Node *param, size_t index);
