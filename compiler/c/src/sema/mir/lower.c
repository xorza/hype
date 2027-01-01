#include "lower.h"
#include "arms.h"
#include "base/arena.h"
#include "builder.h"
#include "calls.h"
#include "conditions.h"
#include "mir.h"
#include "operands.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/notes.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "syntax/node.h"
#include "values.h"
#include <assert.h>
#include <stdlib.h>

static void loop_body(Lowering *l, const Expr *expr) {
    LoopTargets *outer = l->loop;
    LoopTargets loop = {.head = fresh(&l->b), .exit = fresh(&l->b), .mark = l->cleanup};
    jump(&l->b, loop.head);
    place(&l->b, loop.head);
    const Expr *body = expr->first;
    if (expr->kind == WHILE) {
        conditional(l, body, loop.exit, loop.mark);
        body = body->next;
    }
    l->loop = &loop;
    into(l, body, SIZE_MAX);
    unwind(l, loop.mark, expr);
    jump(&l->b, loop.head);
    l->loop = outer;
    l->cleanup = loop.mark;
    l->may_skip = l->may_skip || expr->type.kind == NEVER;
    place(&l->b, loop.exit);
}
static void bind_storage(Lowering *l, const Expr *shape, Cleanup *oldest_defer) {
    if (shape->kind != BOUND && shape->kind != LET) {
        for (const Expr *item = shape->first; item; item = item->next) {
            bind_storage(l, item, oldest_defer);
            if (shape->kind == ALTERNATIVE) {
                break;
            }
        }
        return;
    }
    Binding *binding = shape->value.binding;
    binding->slot = local(l, binding->type, binding->name);
    // All locals outlive every deferred call in their own block.
    if (oldest_defer) {
        Cleanup *storage = l->cleanup;
        l->cleanup = storage->outer;
        storage->outer = oldest_defer->outer;
        oldest_defer->outer = storage;
    }
}
static void chosen_value(Lowering *l, const Expr *e, size_t dest) {
    Cleanup *mark = l->cleanup;
    into(l, e, dest);
    unwind(l, mark, e);
}
static void lower_choice(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *first = expr->first;
    assert(first);
    if (l->branches == ONE_BRANCH || !first->next) {
        for (size_t i = 0; i < expr->value.chosen; i++) {
            assert(first->next);
            first = first->next;
        }
        chosen_value(l, first, dest);
        return;
    }
    l->saw_choice = true;
    size_t count = 0;
    for (const Expr *e = first->next; e; e = e->next) {
        ++count;
    }
    BasicBlock *start = fresh(&l->b);
    SwitchCase *cases = NEW(&l->scratch, SwitchCase, count);
    for (size_t i = 0; i < count; ++i) {
        cases[i] = (SwitchCase){.value = i + 1, .target = fresh(&l->b)};
    }
    const Operand chosen = {
        .type = primitive("usize"), .slot = SIZE_MAX, .value = expr->value.chosen};
    emit_switch(&l->b, chosen, cases, count, start);
    BasicBlock *join = fresh(&l->b);
    const Expr *value = first;
    for (size_t i = 0; i <= count; ++i, value = value->next) {
        place(&l->b, i ? cases[i - 1].target : start);
        chosen_value(l, value, dest);
        jump(&l->b, join);
    }
    place(&l->b, join);
}
static void lower_block(Lowering *l, const Expr *expr, size_t dest) {
    const Expr *arg = expr->first;
    Cleanup *outer = l->cleanup;
    Cleanup *oldest_defer = NULL;
    bool has_tail = false;
    for (const Expr *stmt = arg; stmt; stmt = stmt->next) {
        has_tail = !expr->value.statements_only && stmt->kind != LET && stmt->kind != UNPACK &&
                   stmt->kind != DEFER;
        if (stmt->kind == DEFER) {
            cleanup(l, NULL, stmt->first);
            if (!oldest_defer) {
                oldest_defer = l->cleanup;
            }
            continue;
        }
        Cleanup *mark = l->cleanup;
        if (stmt->kind == LET || stmt->kind == UNPACK) {
            bind_storage(l, stmt->kind == LET ? stmt : stmt->first, oldest_defer);
            mark = l->cleanup;
            if (stmt->kind == LET) {
                into(l, stmt->first, stmt->value.binding->slot);
            } else {
                unpack(l, stmt);
            }
        } else {
            into(l, stmt, stmt->next || expr->value.statements_only ? SIZE_MAX : dest);
        }
        unwind(l, mark, stmt);
    }
    unwind(l, outer, expr);
    if (!has_tail) {
        write_unit(l, expr, dest);
    }
}
// The value ends here, and what it was made with ends with the statement.
static void lower_drop(Lowering *l, const Expr *expr) {
    const Expr *value = expr->first;
    if (!needs_drop(value->type)) {
        into(l, value, SIZE_MAX);
        return;
    }
    const size_t slot = local(l, value->type, NULL);
    Cleanup *held = l->cleanup;
    into(l, value, slot);
    end_storage(l, held->storage, expr);
    Cleanup **at = &l->cleanup;
    while (*at != held) {
        at = &(*at)->outer;
    }
    *at = held->outer;
}
void into(Lowering *l, const Expr *expr, size_t dest) {
    // What is wrong was told of, and its body is not lowered.
    assert(expr->type.kind != UNKNOWN);
    const Expr *arg = expr->first;
    switch (expr->kind) {
    case CHOSEN:
        lower_choice(l, expr, dest);
        break;
    case BLOCK:
        lower_block(l, expr, dest);
        break;
    case FUNCTION_ADDRESS:
        emit_value(l, (Instruction){.kind = FUNCTION_REF,
                                    .at = expr,
                                    .type = expr->type,
                                    .dest = dest,
                                    .data.function = expr->value.callee});
        break;
    case SHADER: {
        if (dest == SIZE_MAX) {
            dest = local(l, expr->type, NULL);
        }
        const Operand forms = project(l->b.storage, (Operand){.type = expr->type, .slot = dest},
                                      &record_of(expr->type)->members[0]);
        emit_value(l, (Instruction){.kind = SHADER_REF,
                                    .at = expr,
                                    .type = forms.type,
                                    .dest = dest,
                                    .field = forms.field,
                                    .data.function = expr->value.callee});
        // What is set of it is so later.
        const Operand fixed = project(l->b.storage, (Operand){.type = expr->type, .slot = dest},
                                      &record_of(expr->type)->members[1]);
        Operand *zero = NEW(l->b.storage, Operand, 1);
        *zero = number_operand(primitive("u32"), 0);
        emit_value(l, (Instruction){.kind = REPEAT_VALUE,
                                    .at = expr,
                                    .type = fixed.type,
                                    .dest = dest,
                                    .field = fixed.field,
                                    .args = zero,
                                    .arg_count = 1});
        break;
    }
    case CALL_FN:
    case CALL:
        lower_call(l, expr, dest);
        break;
    case BUILTIN:
        lower_builtin(l, expr, dest);
        break;
    case UNARY:
        lower_unary(l, expr, dest);
        break;
    case SEQUENCE_LENGTH:
        lower_length(l, expr, dest);
        break;
    case MATCH:
        lower_match(l, expr, dest);
        break;
    case IS:
    case BINARY:
        lower_test(l, expr, dest);
        break;
    case IMPLEMENTATION:
    case UNMARK:
    case ERASE:
    case OWN:
    case TO_POINTER:
    case UNSIZE:
        lower_cast(l, expr, dest);
        break;
    case CLOSURE:
    case ARRAY:
    case VARIANT:
    case STRUCT:
    case TUPLE:
        lower_parts(l, expr, dest);
        break;
    case BORROW:
        lower_borrow(l, expr, dest);
        break;
    case INDEX:
    case SLICE:
    case DEREF:
    case PROJECT:
    case LITERAL:
    case PARAM_VALUE:
    case GLOBAL:
    case TAKE:
    case BINDING:
        if (expr->kind == LITERAL && expr->type.kind == UNIT) {
            write_unit(l, expr, dest);
            break;
        }
        if (dest == SIZE_MAX &&
            (expr->kind == LITERAL || expr->kind == PARAM_VALUE || expr->kind == GLOBAL)) {
            break;
        }
        {
            const Operand value = expr->kind == GLOBAL ? named_data(l, expr) : operand(l, expr);
            emit_value(l, (Instruction){
                              .kind = COPY, .dest = dest, .args = (Operand[1]){value}, .at = expr});
        }
        break;
    case DROP:
        lower_drop(l, expr);
        write_unit(l, expr, dest);
        break;
    case IF:
        lower_if(l, expr, dest);
        if (!arg->next->next) {
            write_unit(l, expr, dest);
        }
        break;
    case LOOP:
    case WHILE:
        loop_body(l, expr);
        write_unit(l, expr, dest);
        break;
    case BREAK:
    case CONTINUE: {
        LoopTargets *loop = l->loop;
        if (!loop) {
            abort();
        }
        Cleanup *saved = l->cleanup;
        unwind(l, loop->mark, expr);
        jump(&l->b, expr->kind == BREAK ? loop->exit : loop->head);
        l->cleanup = saved;
        dead_block(l);
        break;
    }
    case RETURN: {
        if (arg) {
            into(l, arg, 0);
        }
        Cleanup *saved = l->cleanup;
        unwind(l, NULL, expr);
        emit(&l->b, (Instruction){.kind = RET, .at = expr});
        l->cleanup = saved;
        dead_block(l);
        break;
    }
    case LET:
    case UNPACK:
    case WILD:
    case BOUND:
    case ALTERNATIVE:
    case ARM:
    case DEFER:
        abort();
    }
}
void lower(Checked *checked, Function *first) {
    for (Function *f = first; f; f = f->next) {
        // No walk of what runs comes to a `gpu fn`, whose moves and borrows are held here.
        if (!f->origin &&
            (!checked->discard_mir || f->generics.count || f->waits || stage_of(f) == V_GPU)) {
            lower_body(checked, f, checked->program->arena);
        }
    }
}
// Locals keep their declaration numbers even where a path to the end of a scope is dead.
static void keep_reached(Lowering *l) {
    Mir *mir = l->b.mir;
    BasicBlock **work = (BasicBlock **)NEW(&l->scratch, BasicBlock *, mir->block_count);
    size_t count = 1;
    *work = mir->blocks;
    mir->blocks->id = SIZE_MAX;
    for (size_t j = 0; j < count; ++j) {
        const Instruction *end = work[j]->last;
        for (size_t n = 0; n < successor_count(end); ++n) {
            BasicBlock *next = successor(end, n);
            if (next->id != SIZE_MAX) {
                next->id = SIZE_MAX;
                work[count++] = next;
            }
        }
    }
    BasicBlock *block = mir->blocks;
    mir->block_count = 0;
    mir->blocks = mir->end = NULL;
    while (block) {
        BasicBlock *next = block->next;
        if (block->id == SIZE_MAX) {
            append_block(mir, block);
        }
        block = next;
    }
    assert(mir->block_count == count);
}
static bool build_body(Function *f, Lowering l) {
    Arena *storage = l.b.storage;
    f->mir = NEW(storage, Mir, 1);
    *f->mir = (Mir){0};
    l.b.mir = f->mir;
    l.scratch.memory = storage->memory;
    (void)add_local(storage, f->mir, f->result, NULL);
    for (size_t i = 0; i < f->arity; i++) {
        const Type type = f->params[i].type;
        (void)add_local(storage, f->mir, type, f->params[i].name);
        if (needs_drop(type)) {
            cleanup(&l, f->mir->last, NULL);
        }
    }
    place(&l.b, fresh(&l.b));
    into(&l, f->body, 0);
    unwind(&l, NULL, f->body);
    emit(&l.b, (Instruction){.kind = RET});

    if (l.may_skip) {
        keep_reached(&l);
    }
    arena_clear(&l.scratch);
    return l.saw_choice;
}
void lower_body(Checked *checked, Function *f, Arena *storage) {
    if (!f->body || f->invalid || f->mir) {
        return;
    }
    // A type with something wrong in it says too little to hold the body to.
    for (size_t i = 0; i < f->arity; ++i) {
        if (incomplete_layout(f->params[i].type)) {
            f->invalid = true;
            return;
        }
    }
    const size_t start = checked->constants.length, first = f->module->syntax->problems.count;
    Relocation *references = checked->relocations;
    Lowering l = {
        .b = {.storage = storage, .checked = checked}, .function = f, .parameter_count = f->arity};
    if (build_body(f, l)) {
        Mir *all = f->mir;
        checked->constants.length = start;
        checked->relocations = references;
        l.branches = ONE_BRANCH;
        (void)build_body(f, l);
        f->mir->all_branches = all;
    }
    note_declaration(f, first);
}
