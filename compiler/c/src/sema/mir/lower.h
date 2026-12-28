#pragma once
#include "mir.h"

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
    Arena *arena;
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
bool lower_comparison_assertion(Builder *b, const Expr *call);
bool lower_primitive(Builder *b, const Expr *expr, size_t dest, Operand *args);
void jump(Builder *b, BasicBlock *to);
void stop_after_never(Builder *b);
void cleanup(Builder *b, const Local *storage, const Expr *defer);
void destroy(Builder *b, Operand target, const Expr *end);
void into(Builder *b, const Expr *expr, size_t dest);
// Ends what is above `mark`, the last first: `end` is what ends it.
void unwind(Builder *b, Cleanup *mark, const Expr *end);
void conditional(Builder *b, const Expr *test, BasicBlock *no, Cleanup *outer);
void lower_match(Builder *b, const Expr *expr, size_t dest);
void lower_is(Builder *b, const Expr *expr, BasicBlock *no, Cleanup *outer);
void unpack(Builder *b, const Expr *stmt);
BasicBlock *fresh(Builder *b);
void place(Builder *b, BasicBlock *block);
Instruction *emit(Builder *b, Instruction value);
size_t local(Builder *b, Type type, const char *name);
Operand operand(Builder *b, const Expr *e);
Operand in_temp(Builder *b, const Expr *e);
bool inert(const Expr *e);
bool promotable(const Expr *e);
size_t promote(Checked *checked, const Expr *e);
// That of a place that is not lent late.
Operand place_operand(Builder *b, const Expr *e);
Operand lend_place(Builder *b, const Expr *borrow, Operand of);
void call_item(Builder *b, const Expr *call, Operand *args, size_t arity, size_t dest);
Operand indexed(Builder *b, const Expr *e);
// The value or the range of `base` that `e` names, which is checked to be there.
Operand part_of(Builder *b, const Expr *e, Operand base, Operand start, Operand end);
void recheck(Builder *b, Operand target, const Expr *at);
