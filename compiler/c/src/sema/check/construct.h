#pragma once
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "source/source.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "variant.h"

typedef enum { WRITTEN_FIELD, IMPLICIT_FIELD } FieldAccess;
typedef struct {
    // Null where the type has none of the name.
    const Member *member;
    // Whether the module may name it.
    bool is_seen;
} FoundMember;

bool check_field_visibility(Checker *c, Type type, const Member *field, Span at,
                            FieldAccess access);
const char *field_name(Checker *c, const Node *n);
const char *declared_name(Type type);
FoundMember find_member(Checker *c, Type type, const Token *at);
void duplicate_field(Checker *c, Span at, const char *name);

Type tuple_type_name(Checker *c, const Node *n);
Expr *tuple_value(Checker *c, const Node *n, Type want);
bool known_fields(Checker *c, const Node *at, Type type);
Expr *construct(Checker *c, const Node *n, Constructor ctor, Type want);
void self_is_no_struct(Checker *c, const Node *at, Type self);
// The value of a type or of a variant that is written so, or null where it is none.
Expr *constructed_value(Checker *c, const Node *n, Type want);
