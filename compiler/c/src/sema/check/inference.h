#pragma once
#include "base/arena.h"
#include "sema/check/expect.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

Type number_variable(Checker *c, const Node *n, Type type);
// Takes what the bounds of the parameters state for what is not known yet of either: `T` of
// `<T, I: Iterator<Item = T>>` is what `I` gives. Where the arguments are whole, what a later line
// says is taken at the end of the body.
void infer_stated(Checker *c, const Node *n, Generics g, bool is_whole);
Type open_impl_owner(Arena *arena, const Implementation *impl);
bool could_be(Type expected, Type found);
void abandon_arguments(Generics args);
void abandon_inference(Type type);
// The type of branches one of which gives the value: the first that one has, `Never` before any,
// and the unknown one where one has an error and none a type. `place` is what the next is checked
// with.
typedef struct {
    Type type;
    Expect place;
} BranchType;
// Takes the value of the next branch. After one with an error, what it leaves open, as a number
// with no type, is not told of: the other may have stated it.
void take_branch(Checker *c, BranchType *of, const Expr *value);
bool known_for(Checker *c, Type type, Lang trait, const Node *at);
void type_needed(Checker *c, Type type, const Node *at);
// Notes that the name `b`, which is declared here, is of a type not known yet, where it is.
void note_open(Checker *c, const Binding *b);
// Adds the parameter `b` of a closure, whose type what stands beside the closure may state.
void add_open_param(Checker *c, const Binding *b);
// Tells of `type` where a value of it is used at `at` and nothing states it yet. A name of no known
// type is told of where it is declared, and what is made of it is not.
bool need_known(Checker *c, Type type, const Node *at);
typedef enum { GIVE_RESULT, NEGATE_VALUE } LateUse;
void delay_use(Checker *c, LateUse use, Expr *value, Type want);
void delay_type(Checker *c, const Node *n, Type want, Type found);
void delay_requirement(Checker *c, const Node *n, const Bound *goal);
// Where the lists of a statement ended when it began.
typedef struct {
    const Variable *variables;
    const struct OpenName *params;
} Marks;
Marks marks_of(const Checker *c);
// Ends a statement that began at `marks`: each of its numbers has its type by now, or is told of,
// and each parameter of its closures has its own, or is noted as a name that has none.
void settle_statement(Checker *c, Marks marks);
// Whether every type in it is known.
bool settle_body(Checker *c);
