#pragma once
#include "check.h"

typedef struct {
    Type owner;
    const Member *field;
    const Variant *variant;
} Reflected;
struct Turn {
    const Turn *outer;
    const char *name;
    Reflected value;
};
typedef struct {
    Turn *first;
    size_t count;
} Turns;
typedef struct Expansion Expansion;
struct Expansion {
    const Node *node;
    const Turn *turn;
    bool selected, original;
    size_t prefix;
    Expansion *next;
};
bool reflects(Checker *c, const Node *node);
Type reflected_type(Checker *c, const Node *node);
const Turn *turn_named(Checker *c, const Node *node);
Turns turns(Checker *c, const Node *loop);
Expr *turns_block(Checker *c, const Node *n, const Node *loop);
void compute_markers(Checker *c);
Expr *marker_call(Checker *c, const Node *n, const Node *callee, const Node *arg);
Expr *reflected_value(Checker *c, const Node *n);
Expr *field_by_name(Checker *c, const Node *n, Expr *value);
Expr *reflected_call(Checker *c, const Node *n, const Node *callee);
const char *reflected_name(Checker *c, const Node *n);
void advance(Expansion *item);
Expansion expand_list(Checker *c, const Node *list, Role role);
