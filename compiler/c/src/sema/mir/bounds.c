#include "bounds.h"
#include "base/arena.h"
#include "builder.h"
#include "mir.h"
#include "operands.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "syntax/node.h"

static Operand temp(Lowering *l, Type type) {
    return (Operand){.slot = local(l, type, NULL), .type = type};
}
static void binary(Lowering *l, Operand dest, Tag op, Operand left, Operand right, const Expr *at) {
    emit(&l->b, (Instruction){.kind = CALCULATE,
                              .at = at,
                              .data.op = op,
                              .dest = dest.slot,
                              .args = (Operand[2]){left, right}});
}
static void check_bound(Lowering *l, const Expr *at, Tag op, Operand left, Operand right,
                        Trap trap) {
    Operand test = temp(l, primitive("bool"));
    binary(l, test, op, left, right, at);
    BasicBlock *next = fresh(&l->b);
    emit(&l->b, (Instruction){.kind = ASSERT_VALUE,
                              .args = (Operand[1]){test},
                              .data.trap = trap,
                              .target = next,
                              .at = at});
    place(&l->b, next);
}
static Operand part(Lowering *l, Operand base, size_t start, size_t end, const Expr *at) {
    Projection *path = NEW(l->b.storage, Projection, 1);
    *path = (Projection){.kind = end == SIZE_MAX ? INDEX_PATH : RANGE_PATH,
                         .step.range = {.start = start, .end = end},
                         .container = base.type,
                         .parent = base.field};
    return (Operand){.slot = base.slot,
                     .field = path,
                     .type = at->type,
                     .source.use = base.slot != SIZE_MAX && base.source.use ? at : NULL};
}
static void check_edge(Lowering *l, const Expr *at, Operand base, Operand pos, Operand length) {
    const Type byte = primitive("u8");
    Operand done = temp(l, primitive("bool"));
    Operand high = temp(l, byte);
    Operand valid = temp(l, primitive("bool"));
    binary(l, done, V_EQ, pos, length, at);
    BasicBlock *inside = fresh(&l->b), *next = fresh(&l->b);
    branch(&l->b, done, 1, next, inside);
    place(&l->b, inside);
    Operand value = part(l, base, pos.slot, SIZE_MAX, at);
    value.type = byte;
    value.source.use = NULL;
    binary(l, high, V_BIT_AND, value, number_operand(byte, 0xc0), at);
    binary(l, valid, V_NE, high, number_operand(byte, 0x80), at);
    emit(&l->b, (Instruction){.kind = ASSERT_VALUE,
                              .args = (Operand[1]){valid},
                              .data.trap = CHAR_EDGE,
                              .target = next,
                              .at = at});
    place(&l->b, next);
}
static Operand length_of(Lowering *l, Operand base, const Expr *at) {
    base.moving = false;
    if (base.slot != SIZE_MAX && base.source.use) {
        base.source.use = at;
    }
    Operand length = temp(l, primitive("usize"));
    emit(&l->b,
         (Instruction){.kind = LENGTH, .dest = length.slot, .args = (Operand[1]){base}, .at = at});
    return length;
}
static void check_range(Lowering *l, const Expr *at, Operand base, Operand start, Operand end,
                        Operand length) {
    if (start.slot != SIZE_MAX) {
        const Operand limit = end.slot == SIZE_MAX ? length : end;
        check_bound(l, at, V_LE, start, limit, SLICE_BOUNDS);
    }
    if (end.slot != SIZE_MAX) {
        check_bound(l, at, V_LE, end, length, SLICE_BOUNDS);
    }
    if (base.type.kind == STR_TYPE) {
        if (start.slot != SIZE_MAX) {
            check_edge(l, at, base, start, length);
        }
        if (end.slot != SIZE_MAX) {
            check_edge(l, at, base, end, length);
        }
    }
}
// What is evaluated after an index can replace the slice that it was checked in.
void recheck(Lowering *l, Operand target, const Expr *at) {
    const Projection *step = target.field;
    if (!step) {
        return;
    }
    target.field = step->parent;
    recheck(l, target, at);
    if (step->kind < INDEX_PATH || !unsized(step->container)) {
        return;
    }
    target.type = step->container;
    Operand length = length_of(l, target, at);
    Operand start = {.type = length.type, .slot = step->step.range.start};
    if (step->kind == INDEX_PATH) {
        check_bound(l, at, V_LT, start, length, INDEX_BOUNDS);
    } else {
        Operand end = {.type = length.type, .slot = step->step.range.end};
        check_range(l, at, target, start, end, length);
    }
}
Operand indexed(Lowering *l, const Expr *e) {
    const Expr *of = e->first;
    Operand base = of->kind == TAKE ? in_temp(l, of) : place_operand(l, of);
    const Expr *arg = of->next;
    Operand start = {.slot = SIZE_MAX}, end = {.slot = SIZE_MAX};
    bool changed = false;
    if (e->kind == INDEX || child(required(e->node, R_INDEX), R_START)) {
        start = in_temp(l, arg);
        changed = !inert(arg);
        arg = arg->next;
    }
    if (arg) {
        end = in_temp(l, arg);
        changed = changed || !inert(arg);
    }
    if (changed) {
        recheck(l, base, e);
    }
    return part_of(l, e, base, start, end);
}
Operand part_of(Lowering *l, const Expr *e, Operand base, Operand start, Operand end) {
    if (e->kind == INDEX) {
        Operand length = length_of(l, base, e);
        check_bound(l, e, V_LT, start, length, INDEX_BOUNDS);
        return part(l, base, start.slot, SIZE_MAX, e);
    }
    const Type position = primitive("usize");
    Operand length = length_of(l, base, e);
    if (e->value.op == V_CLOSED && end.slot != SIZE_MAX) {
        check_bound(l, e, V_LT, end, length, SLICE_BOUNDS);
        Operand after = temp(l, position);
        binary(l, after, V_ADD, end, number_operand(position, 1), e);
        end = after;
    }
    check_range(l, e, base, start, end, length);
    if (start.slot == SIZE_MAX) {
        start = temp(l, position);
        emit(&l->b, (Instruction){.kind = COPY,
                                  .dest = start.slot,
                                  .args = (Operand[1]){number_operand(position, 0)},
                                  .at = e});
    }
    const size_t last = end.slot == SIZE_MAX ? length.slot : end.slot;
    return part(l, base, start.slot, last, e);
}
