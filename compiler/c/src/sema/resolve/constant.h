#pragma once
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

// How many errors are told, and how many of them are of the declarations that the body of the value
// being computed names: taken before one is read, and added to after.
typedef struct {
    size_t told, elsewhere;
} ErrorsElsewhere;

ErrorsElsewhere errors_elsewhere(const Checked *checked);
void add_errors_elsewhere(const Checked *checked, ErrorsElsewhere before);
// The function that a body stands in, whose parameters it names: past each closure and each
// constant of a body, itself for any other.
Function *function_around(Function *f);
Constant *constant_definition(Checker *c, const Node *n, const Token *id, const char *name);
void collect_constant(Checked *checked, const Item *item);
Expr *computed(Checker *c, Constant *constant, const Node *at);
// Whether `f` computes a `comptime` value as a function that is given the heap and returns a
// `Result`.
bool is_fallible(const Function *f);
// The type of what the constant holds that `f` computes: what an `Ok` holds where that
// `is_fallible`.
Type constant_type(const Function *f);
// What picks the code of the `comptime if` or the `comptime match` that `n` starts.
Constant *pick_value(Checker *c, const Node *n);
// Binds the names that `condition`, which `n` declares and which holds, binds: each is a constant.
void bind_what_is_found(Checker *c, const Node *n, const Constant *condition);
Item *constant_decl(Checker *c, const Node *n, const Token *id, const char *name);
Constant *local_value(Checker *c, const Node *n, const Token *id);
