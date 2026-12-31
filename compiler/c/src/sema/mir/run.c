#include "run.h"
#include "base/arena.h"
#include "frame.h"
#include "held.h"
#include "lower.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "sema/types/frame.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include <assert.h>
#include <stdlib.h>

typedef struct {
    Builder b;
    Function *signature;
    const Expr *at;
    Operand *homes;
    BasicBlock **resumes;
    size_t nth;
    Operand frame, task;
} Run;

static Operand temp_slot(Run *r, Type type) {
    return (Operand){.type = type, .slot = add_local(r->b.storage, r->b.mir, type, NULL)};
}

static Operand number(Type type, uint64_t value) {
    return (Operand){.type = type, .slot = SIZE_MAX, .value = value};
}

static Operand part(Run *r, Operand base, size_t offset, Type type) {
    Projection *path = NEW(r->b.storage, Projection, 1);
    *path = (Projection){.kind = BYTE_PATH, .parent = base.field, .offset = offset};
    return (Operand){.slot = base.slot, .field = path, .type = type};
}

static Operand room(Run *r, Operand frame, size_t offset, Type type) {
    return part(r, pointed_to(r->b.storage, frame), offset, type);
}

static void assign(Run *r, Operand dest, Operand source) {
    if (layout_of(source.type).size) {
        emit(&r->b, (Instruction){.kind = COPY,
                                  .dest = dest.slot,
                                  .field = dest.field,
                                  .at = r->at,
                                  .args = &source});
    }
}

static Operand address(Run *r, Operand source) {
    const Type pointer = r->signature->params[0].type;
    const Expr *at = new_expr(r->b.storage, r->at->node, BORROW, pointer, NULL);
    Operand dest = temp_slot(r, pointer);
    emit(&r->b, (Instruction){.kind = ADDRESS, .dest = dest.slot, .args = &source, .at = at});
    return dest;
}

static void state(Run *r, Operand frame, size_t value) {
    const Type word = primitive("u32");
    assign(r, room(r, frame, 0, word), number(word, value));
}

// The table gives the displacement of the run from the start of the closure's captures.
static Operand closure_room(Run *r, Operand job) {
    const Type ptr = r->signature->params[0].type;
    Operand at = temp_slot(r, primitive("usize"));
    emit(&r->b, (Instruction){.kind = DYNAMIC_LAYOUT,
                              .dest = at.slot,
                              .args = &job,
                              .at = r->at,
                              .data.constant = TABLE_ROOM});
    Operand bytes = pointed_to(r->b.storage, part(r, job, 0, ptr));
    Projection *index = NEW(r->b.storage, Projection, 1);
    *index = (Projection){.kind = INDEX_PATH,
                          .parent = bytes.field,
                          .container = ptr,
                          .start = at.slot,
                          .end = SIZE_MAX};
    bytes.field = index;
    return address(r, bytes);
}

static Operand table_word(Run *r, Operand job) {
    return part(r, job, 8, primitive("u64"));
}

static Operand virtual_job(Run *r, Type type, Operand frame, Operand table) {
    Operand job = temp_slot(r, type);
    assign(r, part(r, job, 0, frame.type), frame);
    assign(r, table_word(r, job), table);
    return job;
}

static void poll(Run *r, Function *f, size_t method, Operand job, size_t dest) {
    Operand *args = NEW(r->b.storage, Operand, 2);
    args[0] = job;
    args[1] = r->task;
    BasicBlock *after = fresh(&r->b);
    emit(&r->b,
         (Instruction){.kind = INVOKE,
                       .at = r->at,
                       .dest = dest,
                       .args = args,
                       .target = after,
                       .data.call = &(Invocation){.callee = f, .arity = 2, .method_slot = method}});
    place(&r->b, after);
}

static void run_intrinsic(Run *r, Function *f) {
    Builder *b = &r->b;
    r->at = new_expr(b->storage, f->node, CALL, f->result, NULL);
    add_local(b->storage, b->mir, f->result, NULL);
    Operand job = temp_slot(r, f->params[0].type);
    if (f->intrinsic == RESUME) {
        r->task = temp_slot(r, f->params[1].type);
    }
    place(b, fresh(b));
    const Operand frame = closure_room(r, job);
    if (f->intrinsic == START_RUN) {
        state(r, frame, 0);
        const Type ptr = frame.type;
        assign(r, room(r, frame, 8, ptr), part(r, job, 0, ptr));
    } else {
        const Operand table = table_word(r, job);
        Operand target = virtual_job(r, job.type, frame, table);
        poll(r, r->signature, TABLE_METHODS, target, 0);
    }
    emit(b, (Instruction){.kind = RET});
}

// The first argument of a virtual call is the data pointer. The table selects the body.
static void start_call(Run *r, const Instruction *call, const Wait *wait) {
    const Invocation *of = call->data.call;
    const bool closure = call->at->kind == CALL_FN;
    const Type ptr = r->frame.type;
    Operand target = {.slot = SIZE_MAX};
    if (closure) {
        target = closure_room(r, call->args[0]);
    } else {
        const Operand start = room(r, r->frame, wait->callee, primitive("u8"));
        target = address(r, start);
    }
    state(r, target, 0);
    Layout params = laid_out(ASYNC_STATE_BYTES, ASYNC_STATE_BYTES);
    for (size_t j = 0; j < of->arity; ++j) {
        const Type type = wait_parameter(call, j);
        Operand value = call->args[j];
        if (!j && of->method_slot) {
            value = part(r, value, 0, ptr);
        } else if (lent_to_run(type)) {
            if (wait->copies && wait->copies[j] != SIZE_MAX) {
                Operand to = room(r, r->frame, wait->copies[j], type);
                assign(r, to, value);
                value = to;
            }
            value = address(r, value);
        }
        size_t offset = 0;
        if (!extend_frame(&params, layout_of(value.type), &offset)) {
            abort();
        }
        assign(r, room(r, target, offset, value.type), value);
    }
    if (of->method_slot) {
        size_t words = wait->words;
        if (closure) {
            assign(r, room(r, r->frame, words, ptr), target);
            words += 8;
        }
        Operand table = table_word(r, call->args[0]);
        assign(r, room(r, r->frame, words, table.type), table);
    }
}

static void give(Run *r, uint64_t over) {
    const Type boolean = r->signature->result;
    assign(r, (Operand){.slot = 0, .type = boolean}, number(boolean, over));
    emit(&r->b, (Instruction){.kind = RET});
}

static void suspend(Run *r, const RunFrame *run, size_t nth) {
    const Wait *wait = &run->waits[nth];
    for (size_t j = 0; j < wait->saved_count; ++j) {
        const size_t slot = wait->saved[j];
        const Operand local = r->homes[slot];
        assign(r, room(r, r->frame, run->locals[slot].offset, local.type), local);
    }
    state(r, r->frame, nth + 1);
    give(r, 0);
}

static void wait_for(Run *r, const RunFrame *run, size_t nth, const Instruction *call,
                     BasicBlock *resume) {
    Builder *b = &r->b;
    const Wait *wait = &run->waits[nth];
    const Invocation *of = call->data.call;
    const bool turn = of->callee->intrinsic == END_TURN;
    BasicBlock *polling = turn ? call->target : fresh(b);
    if (turn) {
        suspend(r, run, nth);
    } else {
        start_call(r, call, wait);
        jump(b, polling);
    }
    place(b, resume);
    for (size_t j = 0; j < wait->saved_count; ++j) {
        const size_t slot = wait->saved[j];
        const Operand local = r->homes[slot];
        assign(r, local, room(r, r->frame, run->locals[slot].offset, local.type));
    }
    jump(b, polling);
    if (turn) {
        return;
    }
    place(b, polling);
    Operand frame = {.slot = SIZE_MAX};
    if (call->at->kind == CALL_FN) {
        frame = room(r, r->frame, wait->words, r->frame.type);
    } else {
        const Operand start = room(r, r->frame, wait->callee, primitive("u8"));
        frame = address(r, start);
    }
    Operand target = frame;
    if (of->method_slot) {
        const size_t at = wait->words + (call->at->kind == CALL_FN ? 8U : 0U);
        const Operand table = room(r, r->frame, at, primitive("u64"));
        target = virtual_job(r, call->args[0].type, frame, table);
    }
    Operand over = temp_slot(r, r->signature->result);
    poll(r, of->method_slot ? r->signature : of->callee, of->method_slot, target, over.slot);
    BasicBlock *pending = fresh(b);
    BasicBlock *done = fresh(b);
    emit(b, (Instruction){.kind = SWITCH,
                          .args = &over,
                          .target = pending,
                          .data.branch = &(Branch){.value = 0, .other = done}});
    place(b, pending);
    suspend(r, run, nth);
    place(b, done);
    const Type type = of->callee->result;
    if (layout_of(type).size) {
        Operand result = room(r, frame, result_offset(type), type);
        assign(r, (Operand){.slot = call->dest, .field = call->field, .type = type}, result);
    }
    jump(b, call->target);
}

static const Projection *remap_path(Run *r, const Projection *root, const Projection *path) {
    if (!path) {
        return root;
    }
    Projection *copy = NEW(r->b.storage, Projection, 1);
    *copy = *path;
    copy->parent = remap_path(r, root, path->parent);
    if (path->kind == INDEX_PATH || path->kind == RANGE_PATH) {
        assert(path->start != SIZE_MAX);
        assert(!r->homes[path->start].field);
        copy->start = r->homes[path->start].slot;
        if (path->end != SIZE_MAX) {
            assert(!r->homes[path->end].field);
            copy->end = r->homes[path->end].slot;
        }
    }
    return copy;
}

static void remap(Run *r, size_t *slot, const Projection **path) {
    if (*slot != SIZE_MAX) {
        const Operand base = r->homes[*slot];
        *slot = base.slot;
        *path = remap_path(r, base.field, *path);
    }
}

static void step(Run *r, Instruction *i) {
    const RunFrame *run = r->b.mir->run;
    if (i->kind == LIVE || i->kind == DEAD || i->kind == DEINIT) {
        if (!r->homes[i->dest].field) {
            i->dest = r->homes[i->dest].slot;
            append_instruction(r->b.block, i);
        }
        return;
    }
    if (i->kind == RET) {
        const Operand result = r->homes[0];
        if (layout_of(result.type).size) {
            Operand dest = room(r, r->frame, result_offset(result.type), result.type);
            assign(r, dest, result);
        }
        give(r, 1);
        return;
    }
    if (i->kind >= COPY && i->kind <= INVOKE) {
        remap(r, &i->dest, &i->field);
    }
    for (size_t j = 0; j < input_count(i); ++j) {
        remap(r, &i->args[j].slot, &i->args[j].field);
    }
    if (i->kind == INVOKE && i->data.call->callee->intrinsic == CURRENT_TASK) {
        assign(r, (Operand){.type = r->task.type, .slot = i->dest, .field = i->field}, r->task);
        jump(&r->b, i->target);
        return;
    }
    if (is_wait(i)) {
        assert(i->at);
        const size_t nth = r->nth++;
        assert(nth < run->wait_count);
        assert(run->waits[nth].block == r->b.block);
        wait_for(r, run, nth, i, r->resumes[nth]);
        return;
    }
    append_instruction(r->b.block, i);
}

static void run_body(Run *r, const Mir *source) {
    Builder *b = &r->b;
    RunFrame *run = source->run;
    b->mir->run = run;
    r->homes = NEW(&b->scratch, Operand, source->count);
    r->at = new_expr(b->storage, b->function->node, CALL, r->signature->result, NULL);
    add_local(b->storage, b->mir, r->signature->result, NULL);
    r->frame = temp_slot(r, r->signature->params[0].type);
    r->task = temp_slot(r, r->signature->params[1].type);
    for (const Local *local = source->locals; local; local = local->next) {
        const Spot spot = run->locals[local->slot];
        Operand *home = &r->homes[local->slot];
        if (spot.storage == IN_FRAME) {
            *home = room(r, r->frame, spot.offset, local->type);
        } else if (spot.storage == INDIRECT_PARAM || spot.storage == INDIRECT_ON_STACK) {
            const Type pointer = reference_to(b->storage, MUT_REF, local->type);
            const Operand at = spot.storage == INDIRECT_PARAM
                                   ? room(r, r->frame, spot.offset, pointer)
                                   : temp_slot(r, pointer);
            *home = pointed_to(b->storage, at);
        } else {
            *home = (Operand){.type = local->type,
                              .slot = add_local(b->storage, b->mir, local->type, local->name)};
        }
    }
    place(b, fresh(b));
    if (run->wait_count) {
        BasicBlock *start = fresh(b);
        r->resumes = (BasicBlock **)NEW(&b->scratch, BasicBlock *, run->wait_count);
        Branch dispatch = {.value = 1, .other = start};
        SwitchCase **tail = &dispatch.more;
        for (size_t j = 0; j < run->wait_count; ++j) {
            r->resumes[j] = fresh(b);
            if (j) {
                *tail = NEW(b->storage, SwitchCase, 1);
                **tail = (SwitchCase){.value = j + 1, .target = r->resumes[j]};
                tail = &(*tail)->next;
            }
        }
        Operand saved = room(r, r->frame, 0, primitive("u32"));
        emit(b, (Instruction){.kind = SWITCH,
                              .target = r->resumes[0],
                              .args = &saved,
                              .data.branch = &dispatch});
        place(b, start);
    }
    for (size_t j = 1; j <= b->function->arity; ++j) {
        const Spot spot = run->locals[j];
        const Operand home = r->homes[j];
        if (spot.storage == INDIRECT_ON_STACK) {
            const Type pointer = reference_to(b->storage, MUT_REF, home.type);
            assign(r, (Operand){.type = pointer, .slot = home.slot},
                   room(r, r->frame, spot.offset, pointer));
        } else if (!home.field) {
            assign(r, home, room(r, r->frame, spot.offset, home.type));
        }
    }
    jump(b, source->blocks);
    BasicBlock *block = source->blocks;
    while (block) {
        BasicBlock *next = block->next;
        Instruction *i = block->first;
        *block = (BasicBlock){.id = SIZE_MAX};
        place(b, block);
        while (i) {
            Instruction *after = i->next;
            if (i->at) {
                r->at = i->at;
            }
            step(r, i);
            i = after;
        }
        block = next;
    }
}

// All targets, including the interpreter, run ordinary MIR after the last user-visible dump.
void lower_runs(Checked *checked) {
    Arena *arena = checked->program->arena;
    Function *signature = NEW(arena, Function, 1);
    *signature =
        (Function){.result = primitive("bool"), .arity = 2, .params = NEW(arena, Binding, 2)};
    const Type byte = primitive("u8");
    signature->params[0] = (Binding){.type = reference_to(arena, MUT_REF, byte)};
    signature->params[1] = (Binding){.type = reference_to(arena, MUT_PTR, byte)};
    for (Function *f = checked->functions; f; f = f->next) {
        if ((!f->mir || !f->mir->run) && f->intrinsic != START_RUN && f->intrinsic != RESUME) {
            continue;
        }
        Mir *m = NEW(arena, Mir, 1);
        *m = (Mir){0};
        Run r = {.b = {.storage = arena,
                       .scratch = {.memory = arena->memory},
                       .mir = m,
                       .function = f,
                       .checked = checked},
                 .signature = signature};
        if (f->mir) {
            assert(f->mir->run);
            run_body(&r, f->mir);
        } else {
            run_intrinsic(&r, f);
        }
        arena_clear(&r.b.scratch);
        f->mir = m;
        prepare_frame(f, arena);
    }
    // Calls above still needed the original parameters and result.
    for (Function *f = checked->functions; f; f = f->next) {
        if (f->mir && f->mir->run) {
            f->arity = signature->arity;
            f->params = signature->params;
            f->result = signature->result;
        }
    }
}
