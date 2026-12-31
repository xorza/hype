#pragma once
#include "base/arena.h"
#include "sema/hir/hir.h"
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
typedef struct {
    // Where the MIR lies, which may go before the program does.
    Arena *storage;
    Arena scratch;
    Mir *mir;
    const Function *function;
    BasicBlock *block;
    Cleanup *cleanup;
    LoopTargets *loop;
    size_t parameter_count;
    // What an instruction that ends a value stands at.
    const Expr *body;
    Checked *checked;
    enum { ALL_BRANCHES, ONE_BRANCH } branches;
    bool saw_choice, may_skip;
} Builder;
Operand *call_arguments(Builder *b, const Expr *arg, size_t arity, Intrinsic op);
void jump(Builder *b, BasicBlock *to);
void stop_after_never(Builder *b);
void cleanup(Builder *b, const Local *storage, const Expr *defer);
void destroy(Builder *b, Operand target, const Expr *end);
void into(Builder *b, const Expr *expr, size_t dest);
// Ends what is above `mark`, the last first: `end` is what ends it.
void unwind(Builder *b, Cleanup *mark, const Expr *end);
void conditional(Builder *b, const Expr *test, BasicBlock *no, Cleanup *outer);
BasicBlock *fresh(Builder *b);
void place(Builder *b, BasicBlock *block);
Instruction *emit(Builder *b, Instruction value);
void emit_switch(Builder *b, Operand key, const SwitchCase *cases, size_t count, BasicBlock *other);
// Goes to `yes` where `key` has the value `value`, and else to `no`.
void branch(Builder *b, Operand key, uint64_t value, BasicBlock *yes, BasicBlock *no);
size_t local(Builder *b, Type type, const char *name);
Operand operand(Builder *b, const Expr *e);
Operand in_temp(Builder *b, const Expr *e);
bool inert(const Expr *e);
// That of a place that is not lent late.
Operand place_operand(Builder *b, const Expr *e);
// Lends `of`, which `borrow` lends in the source, as `type`.
Operand lend_place(Builder *b, const Expr *borrow, Type type, Operand of);
// Calls `callee` where the source has `call`.
void call_item(Builder *b, const Expr *call, Function *callee, Operand *args, size_t arity,
               size_t dest);

void lower_body(Checked *checked, Function *f, Arena *storage);
void lower(Checked *checked, Function *first);
