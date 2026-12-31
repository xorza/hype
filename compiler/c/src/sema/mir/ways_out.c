#include "ways_out.h"
#include "base/arena.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

// What is known of a block, by its number.
typedef struct Way Way;
struct Way {
    // The one that stands for it, itself for the first of its kind, or `NULL` before it is reached.
    BasicBlock *stand;
    // The one of another kind before it in its bucket.
    const BasicBlock *earlier;
    // Which block led to it as it was reached, and how many of those that it leads to were seen.
    BasicBlock *from;
    size_t seen;
};
typedef struct {
    Way *ways;
    // By a hash of what a block does, the first of its kind that was found last.
    const BasicBlock **buckets;
    size_t bucket_count, flags_start, joined;
} WaysOut;

static BasicBlock *stand_of(const WaysOut *w, const BasicBlock *block) {
    BasicBlock *stand = w->ways[block->id].stand;
    assert(stand);
    return stand;
}
// Whether nothing can tell the block from another that does the same: it ends values and storage,
// and notes that it did.
static bool only_ends(const WaysOut *w, const BasicBlock *block) {
    for (const Instruction *i = block->first; i != block->last; i = i->next) {
        if (i->kind != DEAD && (i->kind != COPY || i->dest < w->flags_start)) {
            return false;
        }
    }
    const Instruction *end = block->last;
    return end->kind == DESTROY || end->kind == GOTO || end->kind == RET ||
           (end->kind == SWITCH && end->args->slot != SIZE_MAX &&
            end->args->slot >= w->flags_start);
}
static size_t bucket_of(const WaysOut *w, const BasicBlock *block) {
    uint64_t hash = 0;
    for (const Instruction *i = block->first; i != block->last; i = i->next) {
        hash = (hash ^ i->dest) * UINT64_C(0x9E3779B97F4A7C15);
    }
    const Instruction *end = block->last;
    hash = (hash ^ (uint64_t)end->kind) * UINT64_C(0x9E3779B97F4A7C15);
    if (end->kind == DESTROY) {
        hash = (hash ^ end->dest) * UINT64_C(0x9E3779B97F4A7C15);
    }
    for (size_t nth = 0; nth < successor_count(end); nth++) {
        hash = (hash ^ stand_of(w, successor(end, nth))->id) * UINT64_C(0x9E3779B97F4A7C15);
    }
    return (size_t)((hash ^ (hash >> 32U)) % w->bucket_count);
}
static bool same_way_in(const Projection *one, const Projection *other) {
    for (; one && other; one = one->parent, other = other->parent) {
        if (one == other) {
            return true;
        }
        if (one->kind != other->kind) {
            return false;
        }
        if (one->kind == FIELD_PATH && one->step.member != other->step.member) {
            return false;
        }
        if (one->kind == BYTE_PATH && one->step.offset != other->step.offset) {
            return false;
        }
        if ((one->kind == INDEX_PATH || one->kind == RANGE_PATH) &&
            (one->step.range.start != other->step.range.start ||
             one->step.range.end != other->step.range.end)) {
            return false;
        }
    }
    return one == other;
}
static bool same_end(const WaysOut *w, const BasicBlock *one, const BasicBlock *other) {
    const Instruction *a = one->first, *b = other->first;
    for (; a != one->last && b != other->last; a = a->next, b = b->next) {
        if (a->kind != b->kind || a->dest != b->dest ||
            (a->kind == COPY && a->args->value != b->args->value)) {
            return false;
        }
    }
    if (a != one->last || b != other->last || a->kind != b->kind ||
        successor_count(a) != successor_count(b)) {
        return false;
    }
    if (a->kind == DESTROY && (a->dest != b->dest || !same_way_in(a->field, b->field))) {
        return false;
    }
    if (a->kind == SWITCH && a->args->slot != b->args->slot) {
        return false;
    }
    for (size_t nth = 0; nth < successor_count(a); nth++) {
        if (stand_of(w, successor(a, nth)) != stand_of(w, successor(b, nth)) ||
            (a->kind == SWITCH && nth < a->data.branch.count &&
             a->data.branch.cases[nth].value != b->data.branch.cases[nth].value)) {
            return false;
        }
    }
    return true;
}
// Finds what stands for the block, where that is known of each it leads to but those a loop leads
// back to.
static void settle(WaysOut *w, const BasicBlock *block, const Expr *end) {
    // No other stands for the one that the function starts at.
    if (!block->id || !only_ends(w, block)) {
        return;
    }
    const size_t bucket = bucket_of(w, block);
    for (const BasicBlock *other = w->buckets[bucket]; other; other = w->ways[other->id].earlier) {
        if (same_end(w, block, other)) {
            BasicBlock *stand = stand_of(w, other);
            w->ways[block->id].stand = stand;
            stand->last->at = end;
            w->joined++;
            return;
        }
    }
    w->ways[block->id].earlier = w->buckets[bucket];
    w->buckets[bucket] = block;
}
static void find_from(WaysOut *w, BasicBlock *start, const Expr *end) {
    w->ways[start->id].stand = start;
    for (BasicBlock *block = start; block;) {
        Way *way = &w->ways[block->id];
        if (way->seen < successor_count(block->last)) {
            BasicBlock *next = successor(block->last, way->seen++);
            Way *reached = &w->ways[next->id];
            if (!reached->stand) {
                reached->stand = next;
                reached->from = block;
                block = next;
            }
            continue;
        }
        settle(w, block, end);
        block = way->from;
    }
}
static void lead_to_stands(const WaysOut *w, Instruction *end) {
    if (end->kind == SWITCH) {
        Switch *branch = &end->data.branch;
        for (size_t nth = 0; nth < branch->count; nth++) {
            branch->cases[nth].target = stand_of(w, branch->cases[nth].target);
        }
        branch->other = stand_of(w, branch->other);
    } else if (end->target) {
        end->target = stand_of(w, end->target);
    }
}
void join_ways_out(Arena *scratch, Mir *mir, size_t flags_start, const Expr *end) {
    WaysOut w = {.bucket_count = mir->block_count, .flags_start = flags_start};
    w.ways = NEW(scratch, Way, mir->block_count);
    memset(w.ways, 0, mir->block_count * sizeof(Way));
    w.buckets = (const BasicBlock **)NEW(scratch, const BasicBlock *, w.bucket_count);
    memset((void *)w.buckets, 0, w.bucket_count * sizeof(*w.buckets));
    for (BasicBlock *block = mir->blocks; block; block = block->next) {
        if (!w.ways[block->id].stand) {
            find_from(&w, block, end);
        }
    }
    if (!w.joined) {
        return;
    }
    for (const BasicBlock *block = mir->blocks; block; block = block->next) {
        lead_to_stands(&w, block->last);
    }
    BasicBlock *block = mir->blocks;
    mir->blocks = mir->end = NULL;
    mir->block_count = 0;
    while (block) {
        BasicBlock *next = block->next;
        if (stand_of(&w, block) == block) {
            append_block(mir, block);
        }
        block = next;
    }
}
