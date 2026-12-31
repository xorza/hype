#include "drops.h"
#include "base/arena.h"
#include "mir.h"
#include "paths.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include <assert.h>
#include <string.h>

typedef struct Step Step;
struct Step {
    const Projection *field;
    const Path *guard;
    Step *previous;
};
typedef struct {
    Step *last;
    Path *result;
} Run;

static void push(Arena *arena, Run *run, const Projection *field, Path *guard) {
    if (guard) {
        guard->flagged = true;
    }
    Step *step = NEW(arena, Step, 1);
    *step = (Step){.field = field, .guard = guard, .previous = run->last};
    run->last = step;
}
static void decide(Arena *arena, Run *run, Path *p, const Holding *states, Operand place) {
    Holding any = UNREACHED;
    for (size_t index = 0; index < p->end - p->index; index++) {
        any = (Holding)(any | states[index]);
    }
    if (any == FULL) {
        push(arena, run, place.field, NULL);
    } else if (any == CONDITIONAL) {
        // A pattern deinitializes the whole enum. A later drop must check the active
        // variant before reaching any of its fields.
        if (!p->inner || place.type.kind == ENUM_TYPE) {
            push(arena, run, place.field, p);
            return;
        }
        const Record *record = record_of(place.type);
        for (size_t index = 0; index < record->count; index++) {
            const Member *member = &record->members[index];
            if (!needs_drop(member->type)) {
                continue;
            }
            Path *child = inner_path(p, member);
            const Operand part = project(arena, place, member);
            if (child) {
                decide(arena, run, child, &states[child->index - p->index], part);
            } else if (may_hold(states[0])) {
                push(arena, run, part.field, states[0] == CONDITIONAL ? p : NULL);
            }
        }
    }
}
static Run *plan(const Flow *flow) {
    const Mir *mir = flow->function->mir;
    Run *runs = NEW(flow->scratch, Run, mir->block_count);
    memset(runs, 0, mir->block_count * sizeof(Run));
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        const Instruction *i = b->last;
        if (i->kind == INVOKE && i->dest != SIZE_MAX) {
            runs[i->target->id].result = flow->locals[i->dest];
        } else if (i->kind == DESTROY) {
            const Drop drop = flow->drops[b->id];
            if (drop.at.exact) {
                const Type type = i->field ? i->field->member->type : drop.at.path->local->type;
                decide(flow->arena, &runs[b->id], drop.at.path, drop.states,
                       (Operand){.slot = i->dest, .field = i->field, .type = type});
            } else {
                push(flow->arena, &runs[b->id], i->field, NULL);
            }
        }
    }
    return runs;
}
static void set_flags(const Flow *flow, BasicBlock *block, const Path *p, bool value) {
    for (size_t j = p->index; j < p->end; j++) {
        const Path *part = flow->paths[j];
        if (part->flagged) {
            make_instruction(
                flow->arena, block,
                (Instruction){.kind = COPY,
                              .dest = part->flag,
                              .args = (Operand[1]){
                                  {.type = primitive("bool"), .slot = SIZE_MAX, .value = value}}});
        }
    }
}
static void moved_flags(const Flow *flow, BasicBlock *block, const Instruction *i) {
    for (size_t index = 0; index < input_count(i); index++) {
        const Operand arg = i->args[index];
        if (arg.moving && arg.slot != SIZE_MAX) {
            set_flags(flow, block, find_path(flow->locals[arg.slot], arg.field).path, false);
        }
    }
}
static BasicBlock *additional(Arena *arena, Mir *extra) {
    BasicBlock *block = NEW(arena, BasicBlock, 1);
    *block = (BasicBlock){0};
    append_block(extra, block);
    return block;
}
static bool has_flag(const Flow *flow, const Path *path) {
    for (size_t j = path->index; j < path->end; ++j) {
        if (flow->paths[j]->flagged) {
            return true;
        }
    }
    return false;
}
static void end_drop(const Flow *flow, BasicBlock *out, Mir *extra, const Instruction *i,
                     const Step *last, const Path *flagged) {
    Arena *arena = flow->arena;
    BasicBlock *after = i->target;
    if (flagged) {
        after = additional(arena, extra);
        set_flags(flow, after, flagged, false);
        make_instruction(arena, after, (Instruction){.kind = GOTO, .target = i->target});
    }
    for (const Step *step = last; step; step = step->previous) {
        const Type type = step->field && step->field->kind == FIELD_PATH ? step->field->member->type
                                                                         : i->args[0].type;
        Operand arg = {.type = type};
        Instruction end = {
            .kind = DESTROY, .args = &arg, .dest = i->dest, .field = step->field, .target = after};
        Branch branch = {0};
        if (step->guard) {
            BasicBlock *drop = additional(arena, extra);
            make_instruction(arena, drop, end);
            arg = (Operand){.type = primitive("bool"), .slot = step->guard->flag};
            branch = (Branch){.other = drop};
            end = (Instruction){
                .kind = SWITCH, .args = &arg, .target = after, .data.branch = &branch};
        }
        after = step->previous ? additional(arena, extra) : out;
        make_instruction(arena, after, end);
    }
}
void elaborate_drops(const Flow *flow) {
    Mir *mir = flow->function->mir;
    const size_t locals = mir->count;
    Run *runs = plan(flow);
    bool flags = false;
    for (size_t index = 0; index < flow->count; index++) {
        Path *path = flow->paths[index];
        if (path->flagged) {
            path->flag = add_local(flow->arena, mir, primitive("bool"), NULL);
            flags = true;
        }
    }
    BasicBlock *source = mir->blocks, *out = NULL;
    mir->blocks = mir->end = NULL;
    mir->block_count = 0;
    Mir extra = {0};
    while (source) {
        BasicBlock *next = source->next;
        Instruction *i = source->first;
        const size_t index = source->id;
        const Run *run = &runs[index];
        if (!out) {
            out = source;
            out->first = out->last = NULL;
            append_block(mir, out);
        }
        if (!index && flags) {
            for (size_t j = 1; j < locals; j++) {
                if (flow->locals[j]) {
                    set_flags(flow, out, flow->locals[j], j <= flow->function->arity);
                }
            }
        }
        if (flags && run->result) {
            set_flags(flow, out, run->result, true);
        }
        while (i->kind < INVOKE) {
            Instruction *following = i->next;
            append_instruction(out, i);
            if (flags) {
                moved_flags(flow, out, i);
                if (i->kind >= DEINIT && i->dest != SIZE_MAX && flow->locals[i->dest]) {
                    const Found write = find_path(flow->locals[i->dest], i->field);
                    if (write.exact) {
                        set_flags(flow, out, write.path, i->kind != DEINIT);
                    }
                }
            }
            i = following;
        }
        if (i->kind == DESTROY) {
            // Only this drop and its own end lead to the next block, so an empty drop joins them.
            assert(i->target == next);
            if (run->last) {
                const Found at = flow->drops[index].at;
                end_drop(flow, out, &extra, i, run->last,
                         at.exact && has_flag(flow, at.path) ? at.path : NULL);
                out = NULL;
            }
        } else {
            if (flags) {
                moved_flags(flow, out, i);
            }
            // One that never ends goes to itself, and may have joined the block before it.
            if (i->target == source) {
                i->target = out;
            }
            append_instruction(out, i);
            out = NULL;
        }
        source = next;
    }
    assert(!out);
    for (BasicBlock *block = extra.blocks; block;) {
        BasicBlock *next = block->next;
        append_block(mir, block);
        block = next;
    }
}
