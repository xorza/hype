#pragma once
#include "sema/check/expect.h"
#include "sema/check/variant.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/source.h"
#include "syntax/node.h"
#include "syntax/token.h"

typedef enum { WRITTEN_FIELD, IMPLICIT_FIELD } FieldAccess;
typedef struct {
    // Null where the type has none of the name.
    const Member *member;
    // Whether the module may name it.
    bool is_seen;
} FoundMember;

// What is done with a value of a struct.
typedef enum { MAKES_ONE, TAKES_APART } SealedUse;

// Whether what is checked may put the struct `type` to `use` at `n`: not where it is marked
// `@sealed` and of another package, which is told.
bool may_use(Checker *c, Type type, SealedUse use, const Node *n);
bool check_field_visibility(Checker *c, Type type, const Member *field, Span at,
                            FieldAccess access);
const char *declared_name(Type type);
FoundMember find_member(Checker *c, Type type, const Token *at);

Expr *tuple_value(Checker *c, const Node *n, Expect expect);
bool known_fields(Checker *c, const Node *at, Type type);
Expr *construct(Checker *c, const Node *n, Constructor ctor, Expect expect);
void self_is_no_struct(Checker *c, const Node *at, Type self);
// The value of a type or of a variant that is written so, or null where it is none.
Expr *constructed_value(Checker *c, const Node *n, Expect expect);
