#include "held.h"
#include "base/arena.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "sema/types/frame.h"
#include <assert.h>
#include <string.h>

bool leaves_local(Operand arg) {
    return arg.moving && arg.slot != SIZE_MAX && !through_reference(arg.field);
}

bool is_wait(const Instruction *call) {
    if (call->kind != INVOKE) {
        return false;
    }
    const Function *f = call->data.call->callee;
    return f->waits && (f->intrinsic == NO_INTRINSIC || f->intrinsic == END_TURN);
}

Type wait_parameter(const Instruction *call, size_t index) {
    if (call->at && call->at->kind == CALL_FN) {
        if (!index) {
            return call->args[0].type;
        }
        --index;
    }
    return call->data.call->callee->params[index].type;
}

// Solve a word of locals at a time. A run with many short-lived temporaries and many waits
// needs only one word per block and direction, plus what really crosses the waits.
enum { WIDTH = 64 };
typedef struct {
    const Instruction *instruction;
    uint64_t killed, written, read, moved;
} Step;
typedef struct {
    const BasicBlock *block;
    Step *first, *end;
    uint64_t live, written;
} Flow;

static uint64_t bit(size_t slot) {
    return UINT64_C(1) << (slot % WIDTH);
}
static uint64_t mask(size_t first, size_t slot) {
    return slot - first < WIDTH ? bit(slot) : 0;
}
static uint64_t indices(size_t first, const Projection *field) {
    uint64_t used = 0;
    for (; field; field = field->parent) {
        if (field->kind == INDEX_PATH || field->kind == RANGE_PATH) {
            used |= mask(first, field->start);
            used |= mask(first, field->end);
        }
    }
    return used;
}

static bool own(const Instruction *i) {
    return i->kind == ERASE_TYPE && i->at->kind == OWN;
}

static bool elsewhere(const Spot *locals, size_t slot, const Projection *path) {
    return locals[slot].storage == INDIRECT_PARAM || through_reference(path);
}

static uint64_t before_write(const Spot *locals, size_t first, const Instruction *i,
                             uint64_t live) {
    const uint64_t dest = mask(first, i->dest);
    if (elsewhere(locals, i->dest, i->field)) {
        live |= dest;
    } else if (!i->field) {
        live &= ~dest;
    }
    return live | indices(first, i->field);
}

static Step effects(const Spot *locals, size_t first, const Instruction *i) {
    Step s = {.instruction = i};
    const uint64_t dest = mask(first, i->dest);
    if (i->kind == LIVE || i->kind == DEAD) {
        s.moved = s.killed = dest;
        return s;
    }
    if (i->kind == RET) {
        s.read = mask(first, 0);
        return s;
    }
    if (i->kind == DEINIT) {
        if (!i->field && locals[i->dest].storage != INDIRECT_PARAM) {
            s.moved = dest;
        }
        return s;
    }
    if (i->kind >= COPY && i->kind <= INVOKE) {
        s.read = before_write(locals, first, i, 0);
        if (!elsewhere(locals, i->dest, i->field)) {
            s.written = dest;
            if (!i->field) {
                s.killed = dest;
            }
        }
    }
    const size_t count = input_count(i);
    for (size_t j = 0; j < count; ++j) {
        const Operand arg = i->args[j];
        if (arg.slot == SIZE_MAX) {
            continue;
        }
        const uint64_t value = mask(first, arg.slot);
        s.read |= value | indices(first, arg.field);
        if (arg.moving && !arg.field && locals[arg.slot].storage != INDIRECT_PARAM && !own(i)) {
            s.moved |= value;
        }
    }
    return s;
}

static void join(Flow *flows, const BasicBlock *to, uint64_t written, uint64_t *live,
                 bool *changed) {
    if (!to) {
        return;
    }
    Flow *dest = &flows[to->id];
    *live |= dest->live;
    if (written & ~dest->written) {
        dest->written |= written;
        *changed = true;
    }
}

// A pass that asks for another has added a bit at a block's entry.
static void solve(Flow *flows, size_t count) {
    bool changed = true;
    while (changed) {
        changed = false;
        for (size_t j = 0; j < count; ++j) {
            const Flow *f = &flows[j];
            uint64_t written = f->written;
            for (const Step *s = f->first; s != f->end; ++s) {
                written = (written & ~s->moved) | s->written;
            }
            const Instruction *last = f->block->last;
            uint64_t unused = 0;
            join(flows, last->target, written, &unused, &changed);
            join(flows, other_target(last), written, &unused, &changed);
            for (const SwitchCase *a = more_cases(last); a; a = a->next) {
                join(flows, a->target, written, &unused, &changed);
            }
        }
        for (size_t j = count; j > 0; --j) {
            Flow *f = &flows[j - 1];
            const Instruction *last = f->block->last;
            uint64_t live = 0;
            join(flows, last->target, 0, &live, &changed);
            join(flows, other_target(last), 0, &live, &changed);
            for (const SwitchCase *a = more_cases(last); a; a = a->next) {
                join(flows, a->target, 0, &live, &changed);
            }
            for (const Step *s = f->end; s != f->first;) {
                --s;
                live = (live & ~s->killed) | s->read;
            }
            if (live & ~f->live) {
                f->live |= live;
                changed = true;
            }
        }
    }
}

static bool stays(const RunFrame *run, size_t local) {
    const Spot spot = run->locals[local];
    return spot.storage == IN_FRAME || spot.storage == INDIRECT_PARAM;
}

static bool lends(const Spot *locals, const Instruction *call, size_t index) {
    const Operand value = call->args[index];
    return leaves_local(value) && locals[value.slot].storage != INDIRECT_PARAM &&
           lent_to_run(wait_parameter(call, index));
}

static size_t find_lent(Held *held, const Mir *mir) {
    const Spot *locals = mir->run->locals;
    for (size_t w = 0; w < mir->run->wait_count; ++w) {
        const Instruction *call = mir->run->waits[w].block->last;
        for (size_t arg = 0; arg < call->data.call->arity; ++arg) {
            if (lends(locals, call, arg)) {
                held->lent[call->args[arg].slot] = LENT_AT_WAIT;
            }
        }
    }
    size_t count = 0;
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            ++count;
            if (i->kind == ADDRESS || own(i)) {
                const Operand place = i->args[0];
                if (place.slot != SIZE_MAX && !elsewhere(locals, place.slot, place.field)) {
                    held->lent[place.slot] = ADDRESS_TAKEN;
                }
            }
        }
    }
    return count;
}

static uint64_t *zeros(Arena *arena, size_t count) {
    const size_t words = (count + WIDTH - 1) / WIDTH;
    uint64_t *bits = NEW(arena, uint64_t, words);
    memset(bits, 0, words * sizeof(uint64_t));
    return bits;
}

static void crossing(Arena *scratch, Held *held, const RunFrame *run, const Flow *flows,
                     size_t first, uint64_t *lent, size_t nth) {
    const BasicBlock *block = run->waits[nth].block;
    const Flow *f = &flows[block->id];
    const Instruction *call = block->last;
    uint64_t now = f->written;
    for (const Step *s = f->first; s + 1 < f->end; ++s) {
        now = (now & ~s->moved) | s->written;
    }
    now &= ~(f->end - 1)->moved;
    const uint64_t after = before_write(run->locals, first, call, flows[call->target->id].live);
    uint64_t keep = 0;
    for (size_t arg = 0; arg < call->data.call->arity; ++arg) {
        const Operand value = call->args[arg];
        if (mask(first, value.slot) && lends(run->locals, call, arg)) {
            keep |= bit(value.slot);
        }
    }
    *lent |= keep;
    keep |= now & (*lent | after);
    for (size_t n = WIDTH; n > 0 && keep; --n) {
        if (keep & bit(n - 1)) {
            HeldLocal *p = NEW(scratch, HeldLocal, 1);
            *p = (HeldLocal){.slot = first + n - 1, .next = held->at[nth]};
            held->at[nth] = p;
            uint64_t **waits = &held->waits_of[p->slot];
            if (!*waits) {
                *waits = zeros(scratch, run->wait_count);
            }
            (*waits)[nth / WIDTH] |= bit(nth);
            keep &= ~bit(n - 1);
        }
    }
}

static void conflicts(Arena *scratch, const Mir *mir, Held *held, const Flow *flows, size_t first) {
    const RunFrame *run = mir->run;
    for (size_t j = 0; j < mir->block_count; ++j) {
        uint64_t now = flows[j].written;
        for (const Step *s = flows[j].first; s != flows[j].end; ++s) {
            const uint64_t before = now;
            now = (now & ~s->moved) | s->written;
            const Instruction *i = s->instruction;
            if (i->kind < COPY || i->kind > INVOKE || elsewhere(run->locals, i->dest, i->field)) {
                continue;
            }
            uint64_t **row = &held->together[i->dest];
            if (!*row && (held->lent[i->dest] || mir->layouts[i->dest].size > SAVED_BYTES_MAX)) {
                *row = zeros(scratch, mir->count);
            }
            if (*row) {
                (*row)[first / WIDTH] |= before | now;
            }
        }
    }
}

Held held_over_waits(Arena *scratch, const Function *f) {
    const Mir *mir = f->mir;
    const RunFrame *run = mir->run;
    Held held = {.at = (HeldLocal **)NEW(scratch, HeldLocal *, run->wait_count),
                 .waits_of = (uint64_t **)NEW(scratch, uint64_t *, mir->count),
                 .lent = NEW(scratch, Lending, mir->count),
                 .together = (uint64_t **)NEW(scratch, uint64_t *, mir->count)};
    memset((void *)held.at, 0, run->wait_count * sizeof(*held.at));
    memset((void *)held.waits_of, 0, mir->count * sizeof(*held.waits_of));
    memset(held.lent, 0, mir->count * sizeof(*held.lent));
    memset((void *)held.together, 0, mir->count * sizeof(*held.together));
    if (!run->wait_count) {
        return held;
    }
    const size_t count = find_lent(&held, mir);
    Flow *flows = NEW(scratch, Flow, mir->block_count);
    Step *steps = NEW(scratch, Step, count);
    for (size_t word = (mir->count + WIDTH - 1) / WIDTH; word > 0; --word) {
        const size_t first = (word - 1) * WIDTH;
        Step *step = steps;
        for (const BasicBlock *b = mir->blocks; b; b = b->next) {
            Flow *flow = &flows[b->id];
            *flow = (Flow){.block = b, .first = step};
            for (const Instruction *i = b->first; i; i = i->next) {
                *step++ = effects(run->locals, first, i);
            }
            flow->end = step;
        }
        uint64_t lent = 0;
        for (size_t n = first; n < first + WIDTH && n < mir->count; ++n) {
            if (n && n <= f->arity) {
                flows[0].written |= bit(n);
            }
            if (held.lent[n] == ADDRESS_TAKEN) {
                lent |= bit(n);
            }
        }
        solve(flows, mir->block_count);
        for (size_t i = 0; i < run->wait_count; ++i) {
            crossing(scratch, &held, run, flows, first, &lent, i);
        }
        conflicts(scratch, mir, &held, flows, first);
    }
    return held;
}

bool held_together(const Held *held, const RunFrame *run, size_t a, size_t b) {
    if (stays(run, a) && stays(run, b)) {
        const uint64_t *left = held->together[a];
        const uint64_t *right = held->together[b];
        if ((left && (left[b / WIDTH] & bit(b))) || (right && (right[a / WIDTH] & bit(a)))) {
            return true;
        }
    }
    const uint64_t *of_a = held->waits_of[a];
    const uint64_t *of_b = held->waits_of[b];
    for (size_t i = 0; of_a && of_b && i < (run->wait_count + WIDTH - 1) / WIDTH; ++i) {
        if (of_a[i] & of_b[i]) {
            return true;
        }
    }
    return false;
}
bool held_during(const Held *held, const RunFrame *run, size_t slot, size_t wait) {
    const uint64_t *waits = held->waits_of[slot];
    if (waits && (waits[wait / WIDTH] & bit(wait))) {
        return true;
    }
    if (!stays(run, slot)) {
        return false;
    }
    const Instruction *i = run->waits[wait].block->last;
    const size_t first = slot - slot % WIDTH;
    uint64_t named = indices(first, i->field) | mask(first, i->dest);
    for (size_t j = 0; j < i->data.call->arity; ++j) {
        named |= indices(first, i->args[j].field) | mask(first, i->args[j].slot);
    }
    return (named & bit(slot)) != 0;
}
