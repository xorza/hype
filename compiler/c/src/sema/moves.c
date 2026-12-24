#include "mir.h"
#include <assert.h>
#include <string.h>

// A block's incoming state matters only up to the first assignment or move.
typedef struct Read Read;
struct Read {
    const Expr *use;
    Read *next;
};
typedef struct Effect Effect;
struct Effect {
    const BasicBlock *block;
    Read *reads;
    bool defined;
    const Expr *moved;
    Effect *previous;
};
typedef struct {
    Syntax *syntax;
    const Mir *mir;
    Effect **slots;
    const BasicBlock *block;
} Scan;
typedef struct {
    const BasicBlock *block;
    const Expr *moved;
} Edge;
typedef struct {
    const Effect *effect;
    size_t visited;
} BlockState;

static const Expr *place(const Expr *use) {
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
static void report_move(Syntax *syntax, const Expr *use, const Expr *moved) {
    const Expr *binding = place(use);
    const Span at = span_of(binding->node);
    const Span source = span_of(place(moved)->node);
    for (size_t j = 0; j < syntax->problem_count; j++) {
        const Problem *earlier = &syntax->problems[j];
        if (earlier->span.start == at.start && earlier->span.end == at.end) {
            return;
        }
    }
    Buffer message = {.arena = syntax->arena};
    write_string(&message, "`");
    place_name(&message, place(moved));
    write_string(&message, "` was moved, and holds no value here");
    repeat(&message, 0, 1);
    diagnose(syntax, (Problem){.span = at,
                               .text = message.data,
                               .note_file = &syntax->file,
                               .note_span = source,
                               .note = source.start < at.start
                                           ? "moved here"
                                           : "moved here, in an earlier turn of the loop"});
}
static Effect *effect(Scan *scan, size_t slot) {
    Effect *old = scan->slots[slot];
    if (old && old->block == scan->block) {
        return old;
    }
    Effect *current = NEW(scan->syntax->arena, Effect, 1);
    *current = (Effect){.block = scan->block, .previous = old};
    scan->slots[slot] = current;
    return current;
}
static void observe(Scan *scan, Operand arg) {
    const Expr *use = arg.use;
    if (!use) {
        return;
    }
    const size_t start = word_at(scan->mir, arg.slot, arg.field);
    for (size_t j = 0; j < words(arg.type); j++) {
        Effect *state = effect(scan, start + j);
        if (!state->defined) {
            Read *read = NEW(scan->syntax->arena, Read, 1);
            *read = (Read){use, state->reads};
            state->reads = read;
        } else if (state->moved) {
            report_move(scan->syntax, use, state->moved);
        }
        if (use->kind == TAKE) {
            state->defined = true;
            state->moved = use;
        }
    }
}
static void scan_block(Scan *scan) {
    for (const Instruction *i = scan->block->first; i; i = i->next) {
        if (i->kind == INVOKE || i->kind == ASSEMBLE) {
            const size_t count = i->kind == INVOKE ? i->callee->arity : i->at->type.record->count;
            for (size_t j = 0; j < count; j++) {
                observe(scan, i->args[j]);
            }
        } else {
            observe(scan, i->left);
            observe(scan, i->right);
            observe(scan, i->third);
        }
        if (i->kind <= INVOKE && i->dest != SIZE_MAX) {
            const size_t start = word_at(scan->mir, i->dest, i->field);
            const size_t end =
                i->field ? start + words(i->field->member->type) : scan->mir->offsets[i->dest + 1];
            for (size_t j = start; j < end; j++) {
                Effect *state = effect(scan, j);
                state->defined = true;
                state->moved = NULL;
            }
        }
    }
}
static void enqueue(Edge *queue, size_t *count, BlockState *entries, size_t slot, Edge edge) {
    BlockState *entry = &entries[edge.block->id];
    if (entry->visited != slot) {
        entry->visited = slot;
        queue[(*count)++] = edge;
    }
}
static void successors(Edge *queue, size_t *count, BlockState *entries, size_t slot, Edge edge) {
    const Instruction *end = edge.block->last;
    if (end->target) {
        enqueue(queue, count, entries, slot, (Edge){end->target, edge.moved});
    }
    if (end->other) {
        enqueue(queue, count, entries, slot, (Edge){end->other, edge.moved});
    }
}
static void propagate(Scan *scan, const Mir *mir) {
    Arena *arena = scan->syntax->arena;
    BlockState *entries = NEW(arena, BlockState, mir->block_count);
    memset(entries, 0, mir->block_count * sizeof(*entries));
    Edge *queue = NEW(arena, Edge, mir->block_count);
    // Each word outside the return slot can reach a block with a missing
    // value only once, including across a loop back edge.
    for (size_t slot = mir->offsets[1]; slot < mir->word_count; slot++) {
        size_t count = 0;
        for (const Effect *s = scan->slots[slot]; s; s = s->previous) {
            entries[s->block->id].effect = s;
            if (s->moved) {
                successors(queue, &count, entries, slot, (Edge){s->block, s->moved});
            }
        }
        for (size_t j = 0; j < count; j++) {
            assert(count <= mir->block_count);
            const Edge edge = queue[j];
            const Effect *s = entries[edge.block->id].effect;
            if (s) {
                for (const Read *r = s->reads; r; r = r->next) {
                    report_move(scan->syntax, r->use, edge.moved);
                }
                if (s->defined) {
                    continue;
                }
            }
            successors(queue, &count, entries, slot, edge);
        }
        for (const Effect *s = scan->slots[slot]; s; s = s->previous) {
            entries[s->block->id].effect = NULL;
        }
    }
}
bool check_moves(const Checked *checked) {
    bool valid = true;
    for (const Function *f = checked->functions; f; f = f->next) {
        const Mir *mir = f->mir;
        if (!mir->has_moves) {
            continue;
        }
        Scan scan = {.mir = mir,
                     .syntax = &f->module->syntax,
                     .slots = (Effect **)NEW(checked->program->arena, Effect *, mir->word_count)};
        for (size_t i = 0; i < mir->word_count; ++i) {
            scan.slots[i] = NULL;
        }
        for (scan.block = mir->blocks; scan.block; scan.block = scan.block->next) {
            scan_block(&scan);
        }
        if (mir->block_count > 1) {
            propagate(&scan, mir);
        }
        if (scan.syntax->problem_count) {
            valid = false;
        }
    }
    return valid;
}
