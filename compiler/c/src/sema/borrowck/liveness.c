#include "loans.h"
#include <assert.h>
#include <string.h>

// A part of a list, of blocks for one local or of locals for one block.
typedef struct Link Link;
struct Link {
    size_t of;
    const Link *next;
};
static void add(Arena *scratch, const Link **list, size_t of) {
    Link *link = NEW(scratch, Link, 1);
    *link = (Link){.of = of, .next = *list};
    *list = link;
}
static size_t *marks(Arena *scratch, size_t count) {
    size_t *values = NEW(scratch, size_t, count);
    for (size_t i = 0; i < count; ++i) {
        values[i] = SIZE_MAX;
    }
    return values;
}
static const Link **lists(Arena *scratch, size_t count) {
    const Link **values = (const Link **)NEW(scratch, const Link *, count);
    for (size_t i = 0; i < count; ++i) {
        values[i] = NULL;
    }
    return values;
}

// A local is followed from each block that reads it back to those that write it whole, so the work
// and the memory are by where it is live, and not by the locals and the blocks there are.
typedef struct {
    Arena scratch;
    // Of each local, the blocks that read it before they write it whole, and those that write it.
    const Link **read_in, **written_in;
    // Of each block, those before it, and the locals that are live as it starts and as it ends.
    const Link **before, **first, **last;
} Following;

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
// The regions of the parameters and of the result live as long as the body.
static bool tracked(const Loans *loans, size_t slot) {
    return slot > loans->function->arity && slot != SIZE_MAX && loans->locals[slot].count;
}
static bool writes_whole(const Loans *loans, const Instruction *i) {
    return i->kind >= COPY && i->kind <= INVOKE && !i->field && tracked(loans, i->dest);
}
// `read` and `written` have the last block that each local was read and written in.
static void uses(Loans *loans, Region *region, const BasicBlock *b, Following *f, size_t *read,
                 size_t *written) {
    for (const Instruction *i = b->first; i; i = i->next) {
        if (i->kind == LIVE) {
            continue;
        }
        region->count++;
        for (size_t j = 0; j < inputs(region, i); j++) {
            const size_t slot = read_slot(i, j);
            if (tracked(loans, slot) && written[slot] != b->id && read[slot] != b->id) {
                read[slot] = b->id;
                add(&f->scratch, &f->read_in[slot], b->id);
            }
        }
        if (writes_whole(loans, i) && written[i->dest] != b->id) {
            written[i->dest] = b->id;
            add(&f->scratch, &f->written_in[i->dest], b->id);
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
static void lead_to(Following *f, const BasicBlock *next, size_t block) {
    if (next) {
        add(&f->scratch, &f->before[next->id], block);
    }
}
// Finds where each local is live as a block starts or ends.
static void follow(const Loans *loans, Following *f) {
    const Mir *mir = loans->function->mir;
    // The last local that was found live as each block starts and as it ends, and that it writes.
    size_t *starts = marks(&f->scratch, mir->block_count);
    size_t *ends = marks(&f->scratch, mir->block_count);
    size_t *writes = marks(&f->scratch, mir->block_count);
    size_t *queue = NEW(&f->scratch, size_t, mir->block_count);
    for (size_t slot = 0; slot < mir->count; ++slot) {
        for (const Link *b = f->written_in[slot]; b; b = b->next) {
            writes[b->of] = slot;
        }
        size_t count = 0;
        for (const Link *b = f->read_in[slot]; b; b = b->next) {
            starts[b->of] = slot;
            queue[count++] = b->of;
        }
        for (size_t next = 0; next < count; ++next) {
            add(&f->scratch, &f->first[queue[next]], slot);
            for (const Link *b = f->before[queue[next]]; b; b = b->next) {
                if (ends[b->of] != slot) {
                    ends[b->of] = slot;
                    add(&f->scratch, &f->last[b->of], slot);
                }
                if (writes[b->of] != slot && starts[b->of] != slot) {
                    starts[b->of] = slot;
                    assert(count < mir->block_count);
                    queue[count++] = b->of;
                }
            }
        }
    }
}
static void keep(Loans *loans, size_t slot, Point *begin, Point *end) {
    if (begin < end) {
        LocalInfo *local = &loans->locals[slot];
        LiveRange *range = NEW(loans->arena, LiveRange, 1);
        *range = (LiveRange){.begin = begin, .end = end, .next = local->live};
        local->live = range;
    }
}
// `ends` has none as it is called, nor as it returns.
static void ranges(Loans *loans, size_t id, const Following *f, Point **ends) {
    const Region *region = &loans->regions[id];
    for (const Link *local = f->last[id]; local; local = local->next) {
        ends[local->of] = region->points + region->count;
    }
    for (size_t j = region->count; j; --j) {
        Point *point = &region->points[j - 1];
        const Instruction *i = point->instruction;
        if (writes_whole(loans, i) && ends[i->dest]) {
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
    // What has an end still is live as the block starts.
    for (const Link *local = f->first[id]; local; local = local->next) {
        assert(ends[local->of]);
        keep(loans, local->of, region->points, ends[local->of]);
        ends[local->of] = NULL;
    }
}

void liveness(Loans *loans, const Drop *drops) {
    const Mir *mir = loans->function->mir;
    loans->regions = NEW(loans->arena, Region, mir->block_count);
    memset(loans->regions, 0, mir->block_count * sizeof(Region));
    Following f = {.scratch = {.memory = loans->arena->memory}};
    f.read_in = lists(&f.scratch, mir->count);
    f.written_in = lists(&f.scratch, mir->count);
    f.before = lists(&f.scratch, mir->block_count);
    f.first = lists(&f.scratch, mir->block_count);
    f.last = lists(&f.scratch, mir->block_count);
    size_t *read = marks(&f.scratch, mir->count);
    size_t *written = marks(&f.scratch, mir->count);
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        Region *region = &loans->regions[b->id];
        region->destroying = b->last->kind == DESTROY && may_destroy(b->last->args[0].type) &&
                             destroying(&drops[b->id]);
        uses(loans, region, b, &f, read, written);
        lead_to(&f, b->last->target, b->id);
        lead_to(&f, other_target(b->last), b->id);
        for (const SwitchCase *arm = more_cases(b->last); arm; arm = arm->next) {
            lead_to(&f, arm->target, b->id);
        }
    }
    follow(loans, &f);
    Point **ends = (Point **)NEW(&f.scratch, Point *, mir->count);
    for (size_t slot = 0; slot < mir->count; ++slot) {
        ends[slot] = NULL;
    }
    for (size_t id = 0; id < mir->block_count; ++id) {
        ranges(loans, id, &f, ends);
    }
    arena_clear(&f.scratch);
}
