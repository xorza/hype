#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/mir/builder.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"

typedef struct Cleanup Cleanup;
struct Cleanup {
    const Local *storage;
    const Expr *deferred;
    Cleanup *outer;
};
typedef struct LoopTargets LoopTargets;
struct LoopTargets {
    BasicBlock *head, *exit;
    Cleanup *mark;
};
// Writes the MIR of a body from its HIR.
typedef struct {
    Builder b;
    Arena scratch;
    const Function *function;
    Cleanup *cleanup;
    LoopTargets *loop;
    size_t parameter_count;
    enum { ALL_BRANCHES, ONE_BRANCH } branches;
    bool saw_choice, may_skip;
} Lowering;
Operand *call_arguments(Lowering *l, const Expr *arg, size_t arity, Intrinsic op);
void stop_after_never(Lowering *l);
void cleanup(Lowering *l, const Local *storage, const Expr *defer);
void destroy(Lowering *l, Operand target, const Expr *end);
void into(Lowering *l, const Expr *expr, size_t dest);
// Ends what is above `mark`, the last first: `end` is what ends it.
void unwind(Lowering *l, Cleanup *mark, const Expr *end);
void conditional(Lowering *l, const Expr *test, BasicBlock *no, Cleanup *outer);
// A local that is alive from here to the end of the scope.
size_t local(Lowering *l, Type type, const char *name);
// Writes a value to `dest`, or to a local where that is `SIZE_MAX`, as nothing asks for it.
void emit_value(Lowering *l, Instruction value);
Operand operand(Lowering *l, const Expr *e);
Operand in_temp(Lowering *l, const Expr *e);
bool inert(const Expr *e);
// That of a place that is not lent late.
Operand place_operand(Lowering *l, const Expr *e);
// Lends `of`, which `borrow` lends in the source, as `type`.
Operand lend_place(Lowering *l, const Expr *borrow, Type type, Operand of);
// Calls `callee` where the source has `call`.
void call_item(Lowering *l, const Expr *call, Function *callee, Operand *args, size_t arity,
               size_t dest);

void lower_body(Checked *checked, Function *f, Arena *storage);
void lower(Checked *checked, Function *first);
