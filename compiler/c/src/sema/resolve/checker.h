#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "syntax/node.h"
#include "syntax/token.h"

// A call whose arguments are being checked: what its function gives, with the arguments that its
// parameters stand for, and what the place that it is written in takes.
typedef struct {
    Generics args;
    Type result, want;
    // Whether the type stated where it stands is wrong, which leaves its arguments unstated.
    bool wrong_place;
} Called;
// An effect that a call being checked uses.
typedef struct Asked Asked;
struct Asked {
    const Trait *effect;
    // What is called, and what runs: of a type that is known, a trait's function is the impl's.
    const Function *callee, *runs;
    // Whether the effect's name stands before the dot, and whether the code may use the effect.
    // What is reported of one that it may not is all that is said.
    bool said, allowed;
    const Asked *before;
};
// What the check of one body and of the closures in it keeps until each type in it is known. Every
// list has the last first.
typedef struct {
    Variable *variables;
    Inferred *inferred;
    struct Obligation *obligations;
    struct Matched *matched;
    // The names whose types nothing before their first use states, each an error.
    struct OpenName *open_names;
    // The parameters of the closures of the statements being checked: what stands beside a closure
    // may state the types of its own.
    struct OpenName *open_params;
    // The turns of the `comptime for` loops so far.
    size_t turn_count;
} BodyCheck;
typedef struct {
    Checked *checked;
    Arena *arena;
    Function *function;
    // `NULL` where no body is checked, as in a signature.
    BodyCheck *body;
    Generics generics;
    Syntax *syntax;
    Binding *bindings, *history;
    const struct BlockNames *names;
    struct LoopFrame *frame;
    Module *module;
    const struct Turn *turn;
    size_t type_depth, variant_patterns;
    const Node *field, *picking;
    Record *layout;
    bool invalid_hint;
    // The argument whose type a wrong place of the call's result may have stated.
    const Node *unstated_arg;
    const Node *boxed_arg;
    Type boxed_fn;
    // The call whose value the function returns.
    const Node *returned_call;
    const Called *called;
    // The last first, and those of the innermost call before the others'.
    const Asked *asked;
    Tag exposure;
    bool indirect;
    // A header of an `impl` or a bound.
    bool reading_header;
    // In an `impl` whose type or trait is wrong, where `Self` says nothing.
    bool impl_unread;
    // Of the type being read, where it is one that is kept.
    KeptNames *kept;
    struct NamesInType *collect;
    bool in_unsafe;
} Checker;

void check_error(Checker *c, const Node *n, const char *message);
Expr *make_expr(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first);
size_t node_count(const Node *nodes);

void name_error(Checker *c, const Token *at, const char *reason);
