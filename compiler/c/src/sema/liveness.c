#include "loans.h"
#include <assert.h>
#include <string.h>

static Live *local(Arena *scratch, Region *region, size_t slot) {
    for (Live *item = region->locals; item; item = item->next) {
        if (item->slot == slot) {
            return item;
        }
    }
    Live *item = NEW(scratch, Live, 1);
    *item = (Live){.slot = slot, .next = region->locals};
    region->locals = item;
    return item;
}

// The last use of a loan may be an implicit destructor. A drop after a move
// only reads the place on paths where some part of it still has a value.
static bool destroying(const Drop *drop) {
    if (!drop->path) {
        return true;
    }
    const Path *p = drop->path;
    for (size_t i = 0; i < p->end - p->index; i++) {
        if (may_hold(drop->states[i])) {
            return true;
        }
    }
    return false;
}
// Whether a write to the place reads what a local holds: a part of the local itself is written with
// nothing of it read.
static bool through_reference(const Projection *field) {
    for (; field; field = field->parent) {
        if (field->kind == DEREF_PATH) {
            return true;
        }
    }
    return false;
}
static size_t inputs(const Region *region, const Instruction *i) {
    if (i->kind == RET) {
        return 1;
    }
    if (i->kind == DESTROY) {
        return region->destroying ? 1U : 0U;
    }
    return input_count(i) + (through_reference(i->field) ? 1U : 0U);
}
static size_t read_slot(const Instruction *i, size_t index) {
    if (i->kind == RET) {
        return 0;
    }
    if (index == input_count(i)) {
        return i->dest;
    }
    return i->args[index].slot;
}
static bool tracked(const Loans *loans, size_t slot) {
    return slot > loans->function->arity && slot != SIZE_MAX && loans->locals[slot].count;
}
static bool writes(const Loans *loans, const Instruction *i) {
    return i->kind >= COPY && i->kind <= INVOKE && tracked(loans, i->dest);
}
static void uses(Loans *loans, Region *region, const BasicBlock *b, Arena *scratch) {
    for (const Instruction *i = b->first; i; i = i->next) {
        if (i->kind == LIVE) {
            continue;
        }
        region->count++;
        for (size_t j = 0; j < inputs(region, i); j++) {
            const size_t slot = read_slot(i, j);
            if (tracked(loans, slot)) {
                Live *item = local(scratch, region, slot);
                if (!item->defined) {
                    item->incoming = true;
                }
            }
        }
        if (writes(loans, i) && !i->field) {
            local(scratch, region, i->dest)->defined = true;
        }
    }
    region->points = NEW(loans->arena, Point, region->count);
    size_t index = 0;
    for (const Instruction *i = b->first; i; i = i->next) {
        if (i->kind == LIVE) {
            continue;
        }
        region->points[index++] =
            (Point){.instruction = i, .destroying = region->destroying && i->kind == DESTROY};
    }
}
static bool inherit(Loans *loans, Region *region, const BasicBlock *next, Arena *scratch) {
    bool changed = false;
    if (next) {
        for (Live *item = loans->regions[next->id].locals; item; item = item->next) {
            if (!item->incoming) {
                continue;
            }
            Live *here = local(scratch, region, item->slot);
            here->outgoing = true;
            if (!here->defined && !here->incoming) {
                here->incoming = true;
                changed = true;
            }
        }
    }
    return changed;
}
static void keep(Loans *loans, size_t slot, Point *begin, Point *end) {
    if (begin < end) {
        LocalInfo *local = &loans->locals[slot];
        LiveRange *range = NEW(loans->arena, LiveRange, 1);
        *range = (LiveRange){.begin = begin, .end = end, .next = local->live};
        local->live = range;
    }
}
static void ranges(Loans *loans, Region *region, Point **ends) {
    for (const Live *item = region->locals; item; item = item->next) {
        ends[item->slot] = item->outgoing ? region->points + region->count : NULL;
    }
    for (size_t j = region->count; j; --j) {
        Point *point = &region->points[j - 1];
        const Instruction *i = point->instruction;
        if (writes(loans, i) && !i->field && ends[i->dest]) {
            keep(loans, i->dest, point + 1, ends[i->dest]);
            ends[i->dest] = NULL;
        }
        for (size_t n = 0; n < inputs(region, i); ++n) {
            const size_t slot = read_slot(i, n);
            if (tracked(loans, slot) && !ends[slot]) {
                ends[slot] = point + 1;
            }
        }
    }
    for (const Live *item = region->locals; item; item = item->next) {
        if (ends[item->slot]) {
            keep(loans, item->slot, region->points, ends[item->slot]);
        }
    }
}
void liveness(Loans *loans, const Drop *drops) {
    const Mir *mir = loans->function->mir;
    loans->regions = NEW(loans->arena, Region, mir->block_count);
    memset(loans->regions, 0, mir->block_count * sizeof(Region));
    Arena scratch = {.exhausted = loans->arena->exhausted};
    const BasicBlock **blocks =
        (const BasicBlock **)NEW(&scratch, const BasicBlock *, mir->block_count);
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        blocks[b->id] = b;
        Region *region = &loans->regions[b->id];
        region->destroying = b->last->kind == DESTROY && may_destroy(b->last->args[0].type) &&
                             destroying(&drops[b->id]);
        uses(loans, region, b, &scratch);
    }
    // A simple path to a read crosses at most block_count - 1 edges.
    for (size_t round = 0; round <= mir->block_count; round++) {
        bool changed = false;
        for (size_t id = mir->block_count; id; id--) {
            const Instruction *end = blocks[id - 1]->last;
            Region *r = &loans->regions[id - 1];
            changed |= inherit(loans, r, end->target, &scratch);
            changed |= inherit(loans, r, other_target(end), &scratch);
            for (const SwitchCase *arm = more_cases(end); arm; arm = arm->next) {
                changed |= inherit(loans, r, arm->target, &scratch);
            }
        }
        if (!changed) {
            break;
        }
        assert(round < mir->block_count);
    }
    Point **ends = (Point **)NEW(&scratch, Point *, mir->count);
    for (size_t id = 0; id < mir->block_count; id++) {
        ranges(loans, &loans->regions[id], ends);
        loans->regions[id].locals = NULL;
    }
    arena_clear(&scratch);
}
