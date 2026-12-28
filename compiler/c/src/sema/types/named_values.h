#pragma once
#include "sema/drive/check.h"

typedef struct ValueRef ValueRef;
typedef struct NamesInType {
    ValueRef *first, *last;
} NamesInType;
// `read` of what a declaration writes at `at`, whose values are kept in `names` where none may be
// computed yet.
Type declared_as(Checker *c, const Node *at, Type (*read)(Checker *c, const Node *at),
                 NamesInType *names);
// `type`, or the unknown one where a part of it is wrong.
Type right_whole(Type type);
Argument value_parameter(Checker *c, Constant *constant, const Node *at, Type type);
void see_alias(Checker *c, Constant *name);
// Has the type that `c` reads be one with values, which a default brings.
void see_default(Checker *c);
void prepare_substitution(Checked *checked);
Type with_values(Checker *c, ValueRef *references, Type type);
void settle_name(Checker *c, Constant *name);
