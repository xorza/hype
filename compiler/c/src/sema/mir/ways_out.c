#include "ways_out.h"
#include "base/arena.h"
#include "mir.h"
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
    // How many ways lead to it from the blocks that stay.
    size_t count;
    // Whether it is the end again of the one block that goes on to it.
    bool is_taken_back;
};
typedef struct {
    Way *ways;
    // By a hash of what a block does, the first of its kind that was found last.
    const BasicBlock **buckets;
    size_t bucket_count, flags_start;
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
static void settle(WaysOut *w, const BasicBlock *block) {
    // No other stands for the one that the function starts at.
    if (!block->id || !only_ends(w, block)) {
        return;
    }
    const size_t bucket = bucket_of(w, block);
    for (const BasicBlock *other = w->buckets[bucket]; other; other = w->ways[other->id].earlier) {
        if (same_end(w, block, other)) {
            w->ways[block->id].stand = stand_of(w, other);
            return;
        }
    }
    w->ways[block->id].earlier = w->buckets[bucket];
    w->buckets[bucket] = block;
}
static void find_from(WaysOut *w, BasicBlock *start) {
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
        settle(w, block);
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
// Gives each drop that comes after another instruction a block of its own, as what is before it may
// be what one way out has alone.
static void split(Arena *arena, Mir *mir) {
    BasicBlock *last = mir->end;
    for (BasicBlock *block = mir->blocks;; block = block->next) {
        if (block->last->kind == DESTROY && block->first != block->last) {
            Instruction *before = block->first;
            while (before->next != block->last) {
                before = before->next;
            }
            BasicBlock *apart = NEW(arena, BasicBlock, 1);
            *apart = (BasicBlock){.first = block->last, .last = block->last};
            append_block(mir, apart);
            before->next = NULL;
            block->last = before;
            make_instruction(arena, block, (Instruction){.kind = GOTO, .target = apart});
        }
        if (block == last) {
            return;
        }
    }
}
// A drop that one block alone goes on to is its end again.
static void take_back(const WaysOut *w, BasicBlock *block, size_t split_start) {
    if (block->last->kind != GOTO) {
        return;
    }
    const BasicBlock *next = block->last->target;
    Way *way = &w->ways[next->id];
    if (next->id < split_start || way->count != 1) {
        return;
    }
    way->is_taken_back = true;
    if (block->first == block->last) {
        block->first = next->last;
    } else {
        Instruction *before = block->first;
        while (before->next != block->last) {
            before = before->next;
        }
        before->next = next->last;
    }
    block->last = next->last;
}
void join_ways_out(Arena *arena, Arena *scratch, Mir *mir, size_t flags_start) {
    const size_t split_start = mir->block_count;
    split(arena, mir);
    WaysOut w = {.bucket_count = mir->block_count, .flags_start = flags_start};
    w.ways = NEW(scratch, Way, mir->block_count);
    memset(w.ways, 0, mir->block_count * sizeof(Way));
    w.buckets = (const BasicBlock **)NEW(scratch, const BasicBlock *, w.bucket_count);
    memset((void *)w.buckets, 0, w.bucket_count * sizeof(*w.buckets));
    for (BasicBlock *block = mir->blocks; block; block = block->next) {
        if (!w.ways[block->id].stand) {
            find_from(&w, block);
        }
    }
    for (const BasicBlock *block = mir->blocks; block; block = block->next) {
        if (stand_of(&w, block) == block) {
            lead_to_stands(&w, block->last);
            for (size_t nth = 0; nth < successor_count(block->last); nth++) {
                w.ways[successor(block->last, nth)->id].count++;
            }
        }
    }
    for (BasicBlock *block = mir->blocks; block; block = block->next) {
        if (stand_of(&w, block) == block) {
            take_back(&w, block, split_start);
        }
    }
    BasicBlock *block = mir->blocks;
    mir->blocks = mir->end = NULL;
    mir->block_count = 0;
    while (block) {
        BasicBlock *next = block->next;
        const Way *way = &w.ways[block->id];
        if (way->stand == block && !way->is_taken_back) {
            append_block(mir, block);
        }
        block = next;
    }
}
