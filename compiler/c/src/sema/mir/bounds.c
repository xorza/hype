#include "bounds.h"
#include "base/arena.h"
#include "lower.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "syntax/node.h"

static Operand temp(Builder *b, Type type) {
    return (Operand){.slot = local(b, type, NULL), .type = type};
}
static Operand constant(Type type, uint64_t value) {
    return (Operand){.slot = SIZE_MAX, .type = type, .value = value};
}
static void binary(Builder *b, Operand dest, Tag op, Operand left, Operand right, const Expr *at) {
    emit(b, (Instruction){.kind = CALCULATE,
                          .at = at,
                          .data.op = op,
                          .dest = dest.slot,
                          .args = (Operand[2]){left, right}});
}
static void check_bound(Builder *b, const Expr *at, Tag op, Operand left, Operand right,
                        Trap trap) {
    Operand test = temp(b, primitive("bool"));
    binary(b, test, op, left, right, at);
    BasicBlock *next = fresh(b);
    emit(b, (Instruction){.kind = ASSERT_VALUE,
                          .args = (Operand[1]){test},
                          .data.trap = trap,
                          .target = next,
                          .at = at});
    place(b, next);
}
static Operand part(Builder *b, Operand base, size_t start, size_t end, const Expr *at) {
    Projection *path = NEW(b->storage, Projection, 1);
    *path = (Projection){.kind = end == SIZE_MAX ? INDEX_PATH : RANGE_PATH,
                         .start = start,
                         .end = end,
                         .container = base.type,
                         .parent = base.field};
    return (Operand){.slot = base.slot,
                     .field = path,
                     .type = at->type,
                     .source.use = base.slot != SIZE_MAX && base.source.use ? at : NULL};
}
static void check_edge(Builder *b, const Expr *at, Operand base, Operand pos, Operand length) {
    const Type byte = primitive("u8");
    Operand done = temp(b, primitive("bool"));
    Operand high = temp(b, byte);
    Operand valid = temp(b, primitive("bool"));
    binary(b, done, V_EQ, pos, length, at);
    BasicBlock *inside = fresh(b), *next = fresh(b);
    emit(b, (Instruction){.kind = SWITCH,
                          .args = (Operand[1]){done},
                          .target = next,
                          .data.branch = &(Branch){.value = 1, .other = inside}});
    place(b, inside);
    Operand value = part(b, base, pos.slot, SIZE_MAX, at);
    value.type = byte;
    value.source.use = NULL;
    binary(b, high, V_BIT_AND, value, constant(byte, 0xc0), at);
    binary(b, valid, V_NE, high, constant(byte, 0x80), at);
    emit(b, (Instruction){.kind = ASSERT_VALUE,
                          .args = (Operand[1]){valid},
                          .data.trap = CHAR_EDGE,
                          .target = next,
                          .at = at});
    place(b, next);
}
static Operand length_of(Builder *b, Operand base, const Expr *at) {
    base.moving = false;
    if (base.slot != SIZE_MAX && base.source.use) {
        base.source.use = at;
    }
    Operand length = temp(b, primitive("usize"));
    emit(b,
         (Instruction){.kind = LENGTH, .dest = length.slot, .args = (Operand[1]){base}, .at = at});
    return length;
}
static void check_range(Builder *b, const Expr *at, Operand base, Operand start, Operand end,
                        Operand length) {
    if (start.slot != SIZE_MAX) {
        const Operand limit = end.slot == SIZE_MAX ? length : end;
        check_bound(b, at, V_LE, start, limit, SLICE_BOUNDS);
    }
    if (end.slot != SIZE_MAX) {
        check_bound(b, at, V_LE, end, length, SLICE_BOUNDS);
    }
    if (base.type.kind == STR_TYPE) {
        if (start.slot != SIZE_MAX) {
            check_edge(b, at, base, start, length);
        }
        if (end.slot != SIZE_MAX) {
            check_edge(b, at, base, end, length);
        }
    }
}
// What is evaluated after an index can replace the slice that it was checked in.
void recheck(Builder *b, Operand target, const Expr *at) {
    const Projection *step = target.field;
    if (!step) {
        return;
    }
    target.field = step->parent;
    recheck(b, target, at);
    if (step->kind < INDEX_PATH || !unsized(step->container)) {
        return;
    }
    target.type = step->container;
    Operand length = length_of(b, target, at);
    Operand start = {.type = length.type, .slot = step->start};
    if (step->kind == INDEX_PATH) {
        check_bound(b, at, V_LT, start, length, INDEX_BOUNDS);
    } else {
        Operand end = {.type = length.type, .slot = step->end};
        check_range(b, at, target, start, end, length);
    }
}
Operand indexed(Builder *b, const Expr *e) {
    const Expr *of = e->first;
    Operand base = of->kind == TAKE ? in_temp(b, of) : place_operand(b, of);
    const Expr *arg = of->next;
    Operand start = {.slot = SIZE_MAX}, end = {.slot = SIZE_MAX};
    bool changed = false;
    if (e->kind == INDEX || child(required(e->node, R_INDEX), R_START)) {
        start = in_temp(b, arg);
        changed = !inert(arg);
        arg = arg->next;
    }
    if (arg) {
        end = in_temp(b, arg);
        changed = changed || !inert(arg);
    }
    if (changed) {
        recheck(b, base, e);
    }
    return part_of(b, e, base, start, end);
}
Operand part_of(Builder *b, const Expr *e, Operand base, Operand start, Operand end) {
    if (e->kind == INDEX) {
        Operand length = length_of(b, base, e);
        check_bound(b, e, V_LT, start, length, INDEX_BOUNDS);
        return part(b, base, start.slot, SIZE_MAX, e);
    }
    const Type position = primitive("usize");
    Operand length = length_of(b, base, e);
    if (e->value.op == V_CLOSED && end.slot != SIZE_MAX) {
        check_bound(b, e, V_LT, end, length, SLICE_BOUNDS);
        Operand after = temp(b, position);
        binary(b, after, V_ADD, end, constant(position, 1), e);
        end = after;
    }
    check_range(b, e, base, start, end, length);
    if (start.slot == SIZE_MAX) {
        start = temp(b, position);
        emit(b, (Instruction){.kind = COPY,
                              .dest = start.slot,
                              .args = (Operand[1]){constant(position, 0)},
                              .at = e});
    }
    const size_t last = end.slot == SIZE_MAX ? length.slot : end.slot;
    return part(b, base, start.slot, last, e);
}
