#include "layout.h"
#include <assert.h>
#include <string.h>

static bool forced(OpKind kind) {
    return kind == HARD || kind == EMPTY_LINE || kind == TEXT_LINE || kind == TEXT_END ||
           kind == COMMENT || kind == TRAILING;
}

void fmt_push_op(Layout *layout, Op op) {
    if (layout->count == layout->capacity) {
        const size_t capacity = layout->capacity ? layout->capacity * 2 : 64;
        Op *ops = NEW(layout->arena, Op, capacity);
        if (layout->count) {
            memcpy(ops, layout->ops, layout->count * sizeof(Op));
        }
        layout->ops = ops;
        layout->capacity = capacity;
    }
    layout->ops[layout->count++] = op;
    if (forced(op.kind)) {
        layout->hard++;
    } else if (op.kind == OPEN_GROUP) {
        layout->depth++;
        if (layout->depth > layout->deepest) {
            layout->deepest = layout->depth;
        }
    } else if (op.kind == CLOSE_GROUP) {
        assert(layout->depth);
        layout->depth--;
    }
}
void fmt_truncate_ops(Layout *layout, size_t start) {
    assert(start <= layout->count);
    while (layout->count > start) {
        if (forced(layout->ops[--layout->count].kind)) {
            layout->hard--;
        }
    }
}
Mark fmt_open_group(Layout *layout, GroupKind kind) {
    const size_t start = layout->count;
    fmt_push_op(layout, (Op){.kind = OPEN_GROUP, .as.group = {.kind = kind, .hard = layout->hard}});
    return start;
}
void fmt_close_group(Layout *layout, Mark start, Mark tail) {
    const size_t end = layout->count;
    assert(start < end);
    assert(layout->ops[start].kind == OPEN_GROUP);
    Group *group = &layout->ops[start].as.group;
    group->length = end - start;
    group->hard = layout->hard - group->hard;
    if (tail != NO_TAIL) {
        assert(start < tail);
        assert(tail < end);
        assert(layout->ops[tail].kind == OPEN_GROUP);
        group->tail = tail - start;
    }
    if (group->kind == WHOLE && group->hard) {
        group->fit = tail != NO_TAIL && layout->ops[tail].as.group.hard == group->hard ? FIT_TAIL
                                                                                       : MUST_BREAK;
    }
    fmt_push_op(layout, (Op){.kind = CLOSE_GROUP});
}
