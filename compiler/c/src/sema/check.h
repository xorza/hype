#pragma once
#include "scope.h"

typedef struct Loop Loop;
struct Loop {
    bool breaks;
};
typedef struct {
    Checked *checked;
    Arena *arena;
    Function *function;
    Generics generics;
    Syntax *syntax;
    Binding *bindings, *history;
    Loop *loop;
    Module *module;
    size_t type_depth;
    const Node *field;
    Tag exposure;
    bool indirect;
    bool in_unsafe;
    bool deferred;
} Checker;

typedef enum { GIVEN, PLACE, RETURNED, DISCARD, INVALID_HINT } Expect;

typedef enum { ASSIGN_VALUE, BORROW_VALUE } Change;
void check_error(Checker *c, const Node *n, const char *message);
Expr *make_expr(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first);
size_t node_count(const Node *nodes);
Binding *bind_local(Checker *c, const Node *pat, Type type);
Expr *check_pattern(Checker *c, const Node *pat, const Expr *value, const Binding *outer);
Expr *match_expr(Checker *c, const Node *n, Type want, Expect expect);
Expr *check_condition(Checker *c, const Node *n, bool guarded);
Span list_span(const Node *items);
void check_cases(Checker *c, Expr *expr);
bool expand_patterns(Checker *c, Expr *arm, size_t arity);
Type hint(Checker *c, const Node *n);
Expr *check_as(Checker *c, const Node *n, Type want, Expect expect);
bool read_integer(Checker *c, const Node *n, Type type, uint64_t *bits);
typedef struct {
    Type type;
    const Variant *variant;
    const Node *base;
} Constructor;
Constructor constructor(Checker *c, const Node *n, Type want);
const Member *named_field(Checker *c, Type type, const Variant *variant, const Node *arg);
bool arguments(Checker *c, const Node *n, size_t arity);
const char *field_name(Checker *c, const Node *n);
const Member *find_member(Checker *c, Type type, const Token *at);
void duplicate_field(Checker *c, const Token *at, const char *name);
Type declared_type(Checker *c, const Item *item, const Node *at);
const Parameter *parameter_named(Generics g, const char *name);
Generics parameters(Checker *c, Generics outer, const Node *owner);
bool read_generic_value(Checker *c, const Node *n, Type type, Argument *out);
bool read_arguments(Checker *c, const Node *at, const char *name, Generics args, size_t first,
                    size_t count);
Type default_type(Checker *c, const Item *item, Parameter *p);
Type read_instance(Checker *c, const Item *item, const Node *n);
void infer_from_expr(Checker *c, Generics g, Type pattern, const Node *n);
bool complete_arguments(Checker *c, const Node *n, Generics args);
Type read_array(Checker *c, const Node *n);
Expr *array_literal(Checker *c, const Node *n, Type want, Expect expect);
Expr *index_expr(Checker *c, const Node *n);
bool can_unsize(Type want, Type found);
bool array_place(const Expr *value);
Type read_type(Checker *c, const Node *n);
void collect_functions(Checker *c);
Function *method_named(Type type, const char *name);
bool has_receiver(const Function *f);
void result_sources(Checker *c, Function *f);
void check_receiver(Checker *c, Function *f, const Node *param, size_t index);
bool behind_reference(const Expr *value);
bool taken_in_guard(Checker *c, const Expr *place);
void changeable(Checker *c, const Expr *place, Change change);
Expr *borrow(Checker *c, const Node *n, Expr *place, TypeKind kind);
Expr *deref(Checker *c, const Node *n, Expr *value);
Expr *auto_deref(Checker *c, Expr *value);
Expr *given(Checker *c, Expr *value, Type want, Expect expect);
