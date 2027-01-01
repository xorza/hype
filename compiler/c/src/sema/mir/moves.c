#include "moves.h"
#include "base/arena.h"
#include "mir.h"
#include "paths.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/variance.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

typedef struct {
    const Expr *use;
    size_t order;
} Read;
// What a drop asks of a path: where it is to be written what the path may hold.
typedef struct Asked Asked;
struct Asked {
    Holding *state;
    const Asked *next;
};
typedef struct {
    const Expr *at;
    size_t order;
} Move;
// Only reads and drops before the first write or move depend on how a block was reached.
struct Effect {
    size_t chain;
    Read first;
    const Asked *asked;
    Holding final;
    Move moved;
    Effect *previous;
};
typedef struct MovedUse MovedUse;
struct MovedUse {
    const Expr *use;
    Move moved;
    size_t order;
    MovedUse *next;
};
typedef struct {
    Flow *flow;
    Syntax *syntax;
    const BasicBlock *block;
    size_t order, chain;
    MovedUse *missing;
} Scan;
// A call or a drop ends a block. Blocks of a chain follow one another with one way in and out, so
// only the first read and the last change of a path in it reach another.
typedef struct {
    size_t count;
    // The chain of each block, and the block that ends each chain.
    const size_t *of;
    const BasicBlock **ends;
} Chains;
typedef struct {
    size_t chain;
    Move moved;
} Edge;
typedef struct {
    const Effect *effect;
    // The last pass that came to it, and the last path of which something asks what it held here.
    size_t visited, asking;
} ChainState;
// Which chains lead to each: those of one are in one run, which ends where the next one's starts.
typedef struct {
    const size_t *starts, *chains;
} Predecessors;

static const Expr *place_of(const Expr *use) {
    return use->kind == TAKE ? use->first : use;
}
static void place_name(Buffer *message, const Expr *binding) {
    if (binding->kind == PROJECT) {
        place_name(message, binding->first);
        repeat(message, '.', 1);
        write_string(message, binding->value.member->name);
    } else {
        write_string(message, binding->value.binding->name);
    }
}
static void report_move(Syntax *syntax, const MovedUse *found) {
    static const char here[] = "moved here",
                      earlier_turn[] = "moved here, in an earlier turn of the loop";
    const Expr *binding = place_of(found->use), *moved = place_of(found->moved.at);
    const Span at = span_of(binding->node);
    for (size_t j = 0; j < syntax->problems.count; j++) {
        const Problem *earlier = &syntax->problems.items[j];
        const bool of_move = earlier->note_count && (earlier->notes[0].text == here ||
                                                     earlier->notes[0].text == earlier_turn);
        if (of_move && earlier->span.start == at.start && earlier->span.end == at.end) {
            return;
        }
    }
    Buffer message = {.arena = syntax->arena};
    write_string(&message, "`");
    place_name(&message, moved);
    write_string(&message, "` was moved, and holds no value here");
    repeat(&message, 0, 1);
    // One that comes no sooner in the body than the use is of a turn before.
    const char *when = found->moved.order < found->order ? here : earlier_turn;
    diagnose(syntax, with_note(syntax->arena, (Problem){.span = at, .text = message.data},
                               note_at(syntax, span_of(moved->node), when)));
}
static Effect *effect(Scan *scan, Path *path) {
    Effect *old = path->effects;
    if (old && old->chain == scan->chain) {
        return old;
    }
    Effect *current = NEW(scan->flow->scratch, Effect, 1);
    *current = (Effect){.chain = scan->chain, .previous = old};
    path->effects = current;
    return current;
}
static void apply(Scan *scan, const Read *read, Move moved) {
    if (moved.at && read->use) {
        // Propagation visits paths out of order. Keep the first use in MIR order per move.
        for (MovedUse *use = scan->missing; use; use = use->next) {
            if (place_of(use->moved.at)->node == place_of(moved.at)->node) {
                if (use->order > read->order) {
                    use->order = read->order;
                    use->use = read->use;
                    use->moved = moved;
                }
                return;
            }
        }
        MovedUse *use = NEW(scan->flow->scratch, MovedUse, 1);
        *use = (MovedUse){
            .use = read->use, .moved = moved, .order = read->order, .next = scan->missing};
        scan->missing = use;
    }
}
static void observe(Scan *scan, Effect *state, Read read) {
    read.order = scan->order++;
    if (state->final) {
        apply(scan, &read, state->moved);
    } else if (!state->first.use) {
        state->first.use = read.use;
        state->first.order = read.order;
    }
}
static void ask(const Scan *scan, Effect *of, Holding *state) {
    if (of->final) {
        *state = of->final;
        return;
    }
    Asked *asked = NEW(scan->flow->scratch, Asked, 1);
    *asked = (Asked){.state = state, .next = of->asked};
    of->asked = asked;
}
static void use_operand(Scan *scan, Operand arg) {
    if (arg.slot == SIZE_MAX || (!arg.source.use && !arg.moving)) {
        return;
    }
    Flow *flow = scan->flow;
    Path *local = flow->locals[arg.slot];
    if (!local) {
        assert(!arg.moving);
        return;
    }
    const Found found = find_path(local, arg.field);
    const Path *p = found.path;
    const size_t end = found.exact ? p->end : p->index + 1;
    for (size_t j = p->index; j < end; j++) {
        Effect *state = effect(scan, flow->paths[j]);
        if (arg.source.use) {
            observe(scan, state, (Read){.use = arg.source.use});
        }
        if (arg.moving) {
            assert(found.exact);
            state->final = EMPTY;
            state->moved = (Move){.at = arg.source.use, .order = scan->order++};
        }
    }
}
static void write_place(Scan *scan, const Instruction *i) {
    Flow *flow = scan->flow;
    Path *local = flow->locals[i->dest];
    if (!local) {
        return;
    }
    if (i->field && i->at &&
        ((i->kind >= COPY && i->kind <= INVOKE) || i->field->kind == DEREF_PATH)) {
        Path *parent = find_path(local, i->field->parent).path;
        observe(scan, effect(scan, parent), (Read){.use = i->at});
    }
    const Found found = find_path(local, i->field);
    Path *p = found.path;
    Holding *states = NULL;
    if (i->kind == DESTROY) {
        const size_t count = found.exact ? p->end - p->index : 1;
        states = NEW(flow->scratch, Holding, count);
        memset(states, 0, count * sizeof(Holding));
        flow->drops[scan->block->id] = (Drop){.at = found, .count = count, .states = states};
    }
    if (!found.exact) {
        if (states) {
            ask(scan, effect(scan, p), states);
        }
        return;
    }
    for (size_t j = p->index; j < p->end; j++) {
        Effect *state = effect(scan, flow->paths[j]);
        if (i->at && (states || (i->kind == DEINIT && j == p->index))) {
            observe(scan, state, (Read){.use = i->at});
        }
        if (states) {
            ask(scan, state, &states[j - p->index]);
        }
        state->final = states || i->kind < COPY ? EMPTY : FULL;
        const Expr *at = i->kind == DEINIT || i->kind == DESTROY ? i->at : NULL;
        state->moved = (Move){.at = at, .order = scan->order++};
    }
}
static Chains chains_of(Arena *scratch, const Mir *mir) {
    bool *starts = NEW(scratch, bool, mir->block_count);
    memset(starts, 0, mir->block_count * sizeof(bool));
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        const Instruction *end = b->last;
        if (end->target && end->target == b->next) {
            continue;
        }
        if (b->next) {
            starts[b->next->id] = true;
        }
        for (size_t j = 0; j < successor_count(end); ++j) {
            starts[successor(end, j)->id] = true;
        }
    }
    size_t *of = NEW(scratch, size_t, mir->block_count);
    const BasicBlock **ends =
        (const BasicBlock **)NEW(scratch, const BasicBlock *, mir->block_count);
    size_t count = 0;
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        if (b == mir->blocks || starts[b->id]) {
            ++count;
        }
        of[b->id] = count - 1;
        ends[count - 1] = b;
    }
    return (Chains){.count = count, .of = of, .ends = ends};
}
static void scan_block(Scan *scan) {
    for (const Instruction *i = scan->block->first; i; i = i->next) {
        for (size_t j = 0; j < i->arg_count; j++) {
            use_operand(scan, i->args[j]);
        }
        if (i->kind <= DESTROY && i->dest != SIZE_MAX) {
            write_place(scan, i);
        }
    }
}
static Predecessors predecessors_of(Arena *scratch, const Chains *chains) {
    size_t *starts = NEW(scratch, size_t, chains->count + 1);
    memset(starts, 0, (chains->count + 1) * sizeof(size_t));
    for (size_t chain = 0; chain < chains->count; ++chain) {
        const Instruction *end = chains->ends[chain]->last;
        for (size_t j = 0; j < successor_count(end); ++j) {
            ++starts[chains->of[successor(end, j)->id]];
        }
    }
    // Each is the end of its run, which goes down to the start as the run is filled.
    size_t count = 0;
    for (size_t chain = 0; chain <= chains->count; ++chain) {
        count += starts[chain];
        starts[chain] = count;
    }
    size_t *before = NEW(scratch, size_t, count);
    for (size_t chain = 0; chain < chains->count; ++chain) {
        const Instruction *end = chains->ends[chain]->last;
        for (size_t j = 0; j < successor_count(end); ++j) {
            before[--starts[chains->of[successor(end, j)->id]]] = chain;
        }
    }
    return (Predecessors){.starts = starts, .chains = before};
}
typedef struct {
    const Chains *chains;
    Edge *queue;
    size_t count, stamp, path;
    ChainState *entries;
} Work;
static void enqueue_edge(Work *work, Edge edge) {
    ChainState *entry = &work->entries[edge.chain];
    if (entry->asking == work->path && entry->visited != work->stamp) {
        entry->visited = work->stamp;
        work->queue[work->count++] = edge;
    }
}
static void successors(Work *work, Edge edge) {
    const Instruction *end = work->chains->ends[edge.chain]->last;
    for (size_t j = 0; j < successor_count(end); ++j) {
        const size_t chain = work->chains->of[successor(end, j)->id];
        enqueue_edge(work, (Edge){.chain = chain, .moved = edge.moved});
    }
}
// Finds the chains where it matters what the path of `effects` held before: from each that reads or
// drops it, back to the nearest that say what it holds. A value is of use in few of a long
// function.
static void find_asking(Work *work, const Predecessors *before, const Effect *effects) {
    ++work->path;
    work->count = 0;
    for (const Effect *s = effects; s; s = s->previous) {
        if (s->first.use || s->asked) {
            work->entries[s->chain].asking = work->path;
            work->queue[work->count++].chain = s->chain;
        }
    }
    while (work->count) {
        const size_t of = work->queue[--work->count].chain;
        for (size_t at = before->starts[of]; at < before->starts[of + 1]; ++at) {
            const size_t chain = before->chains[at];
            ChainState *entry = &work->entries[chain];
            if (entry->asking != work->path && !(entry->effect && entry->effect->final)) {
                entry->asking = work->path;
                work->queue[work->count++].chain = chain;
            }
        }
    }
}
// The two possible states of a path each reach a chain at most once.
static void propagate(Scan *scan, const Chains *chains) {
    Flow *flow = scan->flow;
    Work work = {.chains = chains,
                 .entries = NEW(flow->scratch, ChainState, chains->count),
                 .queue = NEW(flow->scratch, Edge, chains->count)};
    memset(work.entries, 0, chains->count * sizeof(ChainState));
    const Predecessors before = predecessors_of(flow->scratch, chains);
    for (size_t index = 0; index < flow->count; ++index) {
        const size_t slot = flow->paths[index]->local->slot;
        if (!slot) {
            continue;
        }
        // Equal-length paths to the same use prefer the earlier predecessor.
        Effect *effects = NULL;
        bool needs_input = false;
        Effect *last = flow->paths[index]->effects;
        while (last) {
            Effect *previous = last->previous;
            last->previous = effects;
            effects = last;
            needs_input = needs_input || last->first.use || last->asked;
            last = previous;
        }
        flow->paths[index]->effects = effects;
        if (!needs_input) {
            continue;
        }
        for (const Effect *s = effects; s; s = s->previous) {
            work.entries[s->chain].effect = s;
        }
        find_asking(&work, &before, effects);
        const Holding initial = slot <= flow->function->arity ? FULL : EMPTY;
        for (unsigned pass = 0; pass < 2; pass++) {
            const Holding state = pass ? FULL : EMPTY;
            work.count = 0;
            work.stamp++;
            if (initial == state) {
                enqueue_edge(&work, (Edge){.chain = 0});
            }
            for (const Effect *s = effects; s; s = s->previous) {
                if (s->final == state) {
                    successors(&work, (Edge){.chain = s->chain, .moved = s->moved});
                }
            }
            for (size_t j = 0; j < work.count; j++) {
                assert(work.count <= chains->count);
                const Edge edge = work.queue[j];
                const Effect *s = work.entries[edge.chain].effect;
                if (s) {
                    apply(scan, &s->first, edge.moved);
                    for (const Asked *asked = s->asked; asked; asked = asked->next) {
                        *asked->state = (Holding)(*asked->state | state);
                    }
                    if (s->final) {
                        continue;
                    }
                }
                successors(&work, edge);
            }
        }
        for (const Effect *s = effects; s; s = s->previous) {
            work.entries[s->chain].effect = NULL;
        }
    }
}
// A marked value stays open as a whole. An unmarked struct is closed when
// each must-close field has been handed on, even if other fields are live.
static bool is_open(const Drop *drop, const Path *path, Type type) {
    if (!must_close(type)) {
        return false;
    }
    const size_t first = path->index - drop->at.path->index;
    if ((type.kind == STRUCT_TYPE || type.kind == TUPLE_TYPE) && !record_of(type)->must_close) {
        for (size_t i = 0; i < record_of(type)->count; i++) {
            const Member *member = &record_of(type)->members[i];
            if (!must_close(member->type)) {
                continue;
            }
            const Path *child = inner_path(path, member);
            if (child ? is_open(drop, child, member->type) : may_hold(drop->states[first])) {
                return true;
            }
        }
        return false;
    }
    for (size_t i = 0; i < path->end - path->index; i++) {
        if (may_hold(drop->states[first + i])) {
            return true;
        }
    }
    return false;
}
static void check_closing(Scan *scan) {
    const Flow *flow = scan->flow;
    for (const BasicBlock *block = flow->function->mir->blocks; block; block = block->next) {
        const Drop *drop = &flow->drops[block->id];
        const Instruction *i = block->last;
        if (i->kind != DESTROY || !i->data.end) {
            continue;
        }
        const Type type = i->type;
        if (drop->at.exact ? !is_open(drop, drop->at.path, type)
                           : !must_close(type) || !may_drop(drop)) {
            continue;
        }
        const Expr *end = i->data.end;
        const char *name = flow->locals[i->dest]->local->name;
        const Span span = end->kind == BLOCK ? end->node->last->span : span_of(end->node);
        const char *what = name ? COMBINE(flow->arena, "`", name, "`") : "this value";
        diagnose(
            scan->syntax,
            (Problem){.span = span,
                      .text = COMBINE(flow->arena, what,
                                      " is must-close, and is neither closed nor passed on here")});
    }
}
static void report_destroyed(const Function *f) {
    Syntax *s = f->module->syntax;
    for (const DestroyedMove *move = f->destroyed_moves; move; move = move->next) {
        diagnose(s, (Problem){.span = span_of(move->at),
                              .text = COMBINE(s->arena, "`", move->owner.name,
                                              "` has a destructor, which runs on the whole value, "
                                              "so no part of it is moved out")});
    }
}
void check_moves(Flow *flow, FlowStage stage) {
    Function *f = flow->function;
    const Mir *mir = f->mir;
    const size_t before = f->module->syntax->problems.error_count;
    if (stage != DROP_CHOSEN) {
        report_destroyed(f);
    }
    collect_paths(flow);
    const Chains chains = chains_of(flow->scratch, mir);
    Scan scan = {.flow = flow, .syntax = f->module->syntax};
    for (scan.block = mir->blocks; scan.block; scan.block = scan.block->next) {
        scan.chain = chains.of[scan.block->id];
        scan_block(&scan);
    }
    propagate(&scan, &chains);
    if (stage != DROP_CHOSEN) {
        for (const MovedUse *use = scan.missing; use; use = use->next) {
            report_move(scan.syntax, use);
        }
        if (!f->origin || f->origin->reflecting) {
            check_closing(&scan);
        }
    }
    if (scan.syntax->problems.error_count != before) {
        f->invalid = true;
    }
}
