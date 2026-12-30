#pragma once
#include "sema/drive/check.h"

// How many errors are told, and how many of them are of the declarations that the body of the value
// being computed names: taken before one is read, and added to after.
typedef struct {
    size_t told, elsewhere;
} ErrorsElsewhere;
ErrorsElsewhere errors_elsewhere(const Checked *checked);
void add_errors_elsewhere(const Checked *checked, ErrorsElsewhere before);
// Notes that the body being checked, where it is of the value being computed, calls `f`.
void note_callee(const Checked *checked, Arena *arena, Function *f);
// Checks the body of `master`, which the value being computed calls: whether nothing is wrong with
// it.
bool check_callee(Checked *checked, Function *master);
// Whether the types of `g`, the arguments of an instance that the value of `c` runs, are right. It
// may run one before their declarations are read, which are read then.
bool prepare_arguments(Checker *c, Generics g);
bool standalone_constant(const Function *f);
// The function that a body stands in, whose parameters it names: past each closure and each
// constant of a body, itself for any other.
Function *function_around(Function *f);
Expr *keep_result(Checker *c);
bool type_name(const Item *item);
bool starts_type(Checker *c, const Node *n);
bool declared_before(const Item *a, const Item *b);
Type named_type(Checker *c, const Item *item, const Node *at);
// As `named_type`, where its variants, its functions or a value of it are named by it: another type
// is reported.
Type named_owner(Checker *c, const Item *item, const Node *at);
// The constant that `n` names, also one that the module may not. Tells nothing.
const Item *constant_item(const Checker *c, const Node *n);
Constant *constant_definition(Checker *c, const Node *n, const Token *id, const char *name);
Expr *constant_instance(Checker *c, const Node *n, Function *f, Generics g);
void declare_defaults(Checker *c, Record *record);
void collect_defaults(Checked *checked, Record *record);
const Item *qualified_constant(Checker *c, const Node *n);
// The value of the constant that `n` names after the dot of a type or an effect: `NULL` where none
// of these stands there.
Expr *associated_value(Checker *c, const Node *n);
// Whether a type or an effect stands before the dot of `n`, an argument of a type. `constant` is
// then the one that is named, and is not computed: none where `n` may not name it, which is told.
bool associated_argument(Checker *c, const Node *n, Constant **constant);
// Tells that the type `owner` has no constant of the name that `n` gives after its dot.
void no_member_constant(Checker *c, const Node *n, const char *owner);
void collect_constant(Checked *checked, const Item *item);
void compute_item(Checker *c, const Item *item, const Node *at);
Expr *computed(Checker *c, Constant *constant, const Node *at);
// What picks the code of the `comptime if` or the `comptime match` that `n` starts.
Constant *pick_value(Checker *c, const Node *n);
// Binds the names that `condition`, which `n` declares and which holds, binds: each is a constant.
void bind_what_is_found(Checker *c, const Node *n, const Constant *condition);
Expr *comptime_expr(Checker *c, const Node *n, Type want, Expect expect);
Expr *local_constant(Checker *c, const Node *n);
Expr *local_check(Checker *c, const Node *n);
