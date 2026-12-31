#include "scopes.h"
#include "base/arena.h"
#include "builder.h"
#include "lower.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include <assert.h>
#include <stdlib.h>

void emit_value(Lowering *l, Instruction value) {
    if (value.dest == SIZE_MAX) {
        value.dest = local(l, written_type(&value), NULL);
    }
    emit(&l->b, value);
}
void dead_block(Lowering *l) {
    l->may_skip = true;
    place(&l->b, fresh(&l->b));
}
void stop_after_never(Lowering *l) {
    jump(&l->b, l->b.block);
    dead_block(l);
}
void cleanup(Lowering *l, const Local *storage, const Expr *defer) {
    Cleanup *action = NEW(&l->scratch, Cleanup, 1);
    *action = (Cleanup){.storage = storage, .deferred = defer, .outer = l->cleanup};
    l->cleanup = action;
}
size_t local(Lowering *l, Type type, const char *name) {
    assert(type.kind != UNKNOWN);
    const size_t slot = add_local(l->b.storage, l->b.mir, type, name);
    emit(&l->b, (Instruction){.kind = LIVE, .dest = slot});
    cleanup(l, l->b.mir->last, NULL);
    return slot;
}
void destroy(Lowering *l, Operand target, const Expr *end) {
    l->b.mir->has_moves = true;
    BasicBlock *next = fresh(&l->b);
    emit(&l->b, (Instruction){.kind = DESTROY,
                              .type = target.type,
                              .dest = target.slot,
                              .field = target.field,
                              .target = next,
                              .at = target.source.use,
                              .data.end = end});
    place(&l->b, next);
}
void end_storage(Lowering *l, const Local *local, const Expr *end) {
    if (needs_drop(local->type)) {
        destroy(l, (Operand){.slot = local->slot, .type = local->type}, end);
    }
    if (local->slot > l->parameter_count) {
        emit(&l->b, (Instruction){.kind = DEAD, .dest = local->slot, .at = end});
    }
}
void unwind(Lowering *l, Cleanup *mark, const Expr *end) {
    while (l->cleanup != mark) {
        Cleanup *action = l->cleanup;
        if (!action) {
            abort();
        }
        l->cleanup = action->outer;
        if (action->deferred) {
            into(l, action->deferred, SIZE_MAX);
            unwind(l, action->outer, action->deferred);
        } else {
            end_storage(l, action->storage, end);
        }
    }
    l->cleanup = mark;
}
Operand in_temp(Lowering *l, const Expr *e) {
    const size_t slot = local(l, e->type, NULL);
    into(l, e, slot);
    return (Operand){.type = e->type, .slot = slot, .moving = !copyable(e->type)};
}
// Writes the `()` of an expression that gives it by no instruction of its own, so that a local has
// its value on each way to where it is read. The result is read by nothing in the body.
void write_unit(Lowering *l, const Expr *expr, size_t dest) {
    if (dest && dest != SIZE_MAX && expr->type.kind == UNIT) {
        emit_value(l, (Instruction){.kind = COPY,
                                    .dest = dest,
                                    .args = (Operand[1]){{.type = expr->type, .slot = SIZE_MAX}},
                                    .at = expr});
    }
}
