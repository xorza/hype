#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

typedef struct {
    Type owner;
    Function *member;
    enum { NO_OWNER, TYPE_OWNER, EFFECT_OWNER } kind;
} MemberConstant;

// Whether a type or an effect stands before the dot of `n`, an argument of a type. `constant` is
// then the one that is named, and is not computed: none where `n` may not name it, which is told.
bool associated_argument(Checker *c, const Node *n, Constant **constant);
// Tells that the type `owner` has no constant of the name that `n` gives after its dot.
void no_member_constant(Checker *c, const Node *n, const char *owner);
Function *associated_item(const Checked *checked, Type type, const char *name);
// What a block of numbers declares under `name`, of a group that some type of `numbers` is in.
Function *number_item(const Checked *checked, Lang numbers, const char *name);
bool accepts_owner(Checker *c, const Token *id, const Function *f, Type owner, Generics g);
bool member_owner(Checker *c, const Node *n, const Function *f, Type *owner);
MemberConstant member_constant(Checker *c, const Node *n);
bool refuse_member(Checker *c, const Node *n, const MemberConstant *found);
