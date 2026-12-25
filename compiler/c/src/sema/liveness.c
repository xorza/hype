#include "loans.h"
#include <assert.h>
#include <string.h>

static Live *local(Loans *loans, Region *region, size_t slot) {
    for (Live *item = region->locals; item; item = item->next) {
        if (item->slot == slot) {
            return item;
        }
    }
    Live *item = NEW(loans->arena, Live, 1);
    *item = (Live){.slot = slot, .next = region->locals};
    region->locals = item;
    return item;
}

static size_t inputs(const Instruction *i) {
    if (i->kind == RET) {
        return 1;
    }
    const bool destructor = i->kind == DESTROY && may_destroy(i->left.type);
    return input_count(i) + (i->field || destructor ? 1U : 0U);
}
static size_t read_slot(const Instruction *i, size_t index) {
    if (i->kind == RET) {
        return 0;
    }
    if (index == input_count(i)) {
        return i->dest;
    }
    return input_at(i, index).slot;
}
static bool tracked(const Loans *loans, size_t slot) {
    return slot != SIZE_MAX && holds_reference(loans->locals[slot]->type);
}
static bool writes(const Loans *loans, const Instruction *i) {
    return i->kind <= INVOKE && tracked(loans, i->dest);
}
static void uses(Loans *loans, Region *region, const BasicBlock *b) {
    for (const Instruction *i = b->first; i; i = i->next) {
        region->count++;
        for (size_t j = 0; j < inputs(i); j++) {
            const size_t slot = read_slot(i, j);
            if (tracked(loans, slot)) {
                Live *item = local(loans, region, slot);
                if (!item->defined) {
                    item->incoming = true;
                }
            }
        }
        if (writes(loans, i) && !i->field) {
            local(loans, region, i->dest)->defined = true;
        }
    }
    region->points = NEW(loans->arena, Point, region->count);
    size_t index = 0;
    for (const Instruction *i = b->first; i; i = i->next) {
        region->points[index++] = (Point){.instruction = i};
    }
}
static bool inherit(Loans *loans, Region *region, const BasicBlock *next) {
    bool changed = false;
    if (next) {
        for (Live *item = loans->regions[next->id].locals; item; item = item->next) {
            if (!item->incoming) {
                continue;
            }
            Live *here = local(loans, region, item->slot);
            here->outgoing = true;
            if (!here->defined && !here->incoming) {
                here->incoming = true;
                changed = true;
            }
        }
    }
    return changed;
}
static void last_uses(Loans *loans, Region *region, bool *live) {
    for (const Live *item = region->locals; item; item = item->next) {
        live[item->slot] = item->outgoing;
    }
    for (size_t j = region->count; j; j--) {
        Point *point = &region->points[j - 1];
        const Instruction *i = point->instruction;
        if (writes(loans, i)) {
            point->kept = live[i->dest];
            if (!i->field) {
                live[i->dest] = false;
            }
        }
        for (size_t n = 0; n < inputs(i); n++) {
            const size_t slot = read_slot(i, n);
            if (tracked(loans, slot) && !live[slot]) {
                LastUse *last = NEW(loans->arena, LastUse, 1);
                *last = (LastUse){slot, point->ends};
                point->ends = last;
                live[slot] = true;
            }
        }
    }
}
void liveness(Loans *loans) {
    const Mir *mir = loans->function->mir;
    loans->regions = NEW(loans->arena, Region, mir->block_count);
    memset(loans->regions, 0, mir->block_count * sizeof(Region));
    const BasicBlock **blocks =
        (const BasicBlock **)NEW(loans->arena, const BasicBlock *, mir->block_count);
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        blocks[b->id] = b;
        uses(loans, &loans->regions[b->id], b);
    }
    // A simple path to a read crosses at most block_count - 1 edges.
    for (size_t round = 0; round <= mir->block_count; round++) {
        bool changed = false;
        for (size_t id = mir->block_count; id; id--) {
            const Instruction *end = blocks[id - 1]->last;
            Region *r = &loans->regions[id - 1];
            changed |= inherit(loans, r, end->target);
            changed |= inherit(loans, r, end->other);
        }
        if (!changed) {
            break;
        }
        assert(round < mir->block_count);
    }
    bool *live = NEW(loans->arena, bool, mir->count);
    for (size_t id = 0; id < mir->block_count; id++) {
        last_uses(loans, &loans->regions[id], live);
    }
}
