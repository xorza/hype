#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

typedef struct ValueRef ValueRef;
typedef Type (*TypeReader)(Checker *c, const Node *at);
// `read` of what a declaration writes at `at`, whose values are kept in `names` where none may be
// computed yet.
Type declared_as(Checker *c, const Node *at, TypeReader read, NamesInType *names);
// `type`, or the unknown one where a part of it is wrong.
Type right_whole(Type type);
Argument value_parameter(Checker *c, Constant *constant, const Node *at, Type type);
// Has the type that `c` reads be one with values, as it writes the name of a type that has them.
void see_name(Checker *c, const KeptType *name);
// Has the type that `c` reads be one with values, where `type`, which it takes in and does not
// write, brings one.
void see_brought(Checker *c, Type type);
void prepare_substitution(Checked *checked);
Type with_values(Checker *c, ValueRef *references, Type type);
// Reads `kept`, which is written at `at`, by `read`, with the scope of `c`.
void read_kept(Checker *c, KeptType *kept, const Node *at, TypeReader read);
// What `kept`, which is read, is: with the values that it names, once they may be computed.
Type settle_kept(Checked *checked, KeptType *kept);
void settle_header_names(Checker *c);
