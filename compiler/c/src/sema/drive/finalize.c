#include "finalize.h"
#include "base/arena.h"
#include "sema/borrowck/loans.h"
#include "sema/hir/hir.h"
#include "sema/mir/destructor.h"
#include "sema/mir/drops.h"
#include "sema/mir/frame.h"
#include "sema/mir/lower.h"
#include "sema/mir/lower_operator.h"
#include "sema/mir/mir.h"
#include "sema/mir/moves.h"
#include "sema/mir/paths.h"
#include "sema/mir/ways_out.h"
#include "sema/program/checked.h"
#include "sema/program/notes.h"

static void check_flow(Function *f, Arena *arena, FlowStage stage) {
    Mir *mir = f->mir;
    Arena scratch = {.memory = arena->memory};
    Flow flow = {.arena = arena, .scratch = &scratch, .function = f};
    const size_t first = f->module->syntax->problems.count;
    if (mir->has_moves) {
        check_moves(&flow, stage);
    }
    if (stage != DROP_CHOSEN) {
        check_loans(&flow);
        note_declaration(f, first);
        if (f->origin) {
            note_instance(f, first);
        }
    }
    if (stage != CHECK_ALTERNATIVES && !f->invalid) {
        const size_t flags_start = mir->count;
        // The last block written is where the body ends.
        const Expr *end = mir->end->last->at;
        if (mir->has_moves) {
            elaborate_drops(&flow);
        }
        join_ways_out(&scratch, mir, flags_start, end);
    }
    arena_clear(&scratch);
}

// What the borrows of a body are held to hangs on what each closure in it asks and ties together.
static void finalize_closures(Checked *checked, const Function *f) {
    Arena *arena = checked->program->arena;
    for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
        if (!inner->facts) {
            lower_body(checked, inner, arena);
            finalize_mir(checked, inner, arena);
        }
    }
}

void check_mir(Checked *checked, Function *f) {
    if (!f->mir || f->invalid || f->mir->is_checked || f->mir->offsets) {
        return;
    }
    Arena *arena = checked->program->arena;
    finalize_closures(checked, f);
    Mir *chosen = f->mir;
    if (chosen->all_branches) {
        // Discarded alternatives are checked with all the closures they contain.
        f->mir = chosen->all_branches;
        check_flow(f, arena, CHECK_ALTERNATIVES);
        f->mir = chosen;
        if (!f->invalid) {
            check_flow(f, arena, DROP_CHOSEN);
        }
    } else {
        check_flow(f, arena, CHECK_BODY);
    }
    chosen->is_checked = true;
}

void finalize_mir(Checked *checked, Function *f, Arena *storage) {
    if (!f->mir || f->invalid || f->mir->offsets) {
        return;
    }
    check_mir(checked, f);
    if (f->invalid) {
        return;
    }
    if (!f->generics.count || f->origin) {
        for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
            Instruction *call = b->last;
            if (call->kind == INVOKE && call->data.call.kind == CALL_DIRECT &&
                call->data.call.callee->trait) {
                (void)lower_operator(checked, f->mir, call);
            }
        }
        expand_destructors(checked, f);
    }
    require_layouts(f);
    prepare_frame(f, storage);
}
