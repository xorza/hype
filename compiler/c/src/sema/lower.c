#include "mir.h"
#include <assert.h>
#include <stdlib.h>

typedef struct Cleanup Cleanup;
struct Cleanup {
    const Local *storage;
    const Expr *deferred;
    Cleanup *outer;
};
typedef struct Loop Loop;
struct Loop {
    BasicBlock *head, *exit;
    Cleanup *mark;
};
typedef struct {
    Arena *arena;
    Mir *mir;
    BasicBlock *block;
    Cleanup *cleanup;
    Loop *loop;
    size_t parameter_count;
} Builder;
static BasicBlock *fresh(Builder *b) {
    BasicBlock *block = NEW(b->arena, BasicBlock, 1);
    *block = (BasicBlock){.id = SIZE_MAX};
    return block;
}
static void place(Builder *b, BasicBlock *block) {
    assert(block->id == SIZE_MAX);
    append_block(b->mir, block);
    b->block = block;
}
static Instruction *emit(Builder *b, Instruction value) {
    if (!b->block) {
        return NULL;
    }
    Instruction *i = NEW(b->arena, Instruction, 1);
    *i = value;
    append_instruction(b->block, i);
    if (i->kind >= INVOKE) {
        b->block = NULL;
    }
    return i;
}
static void jump(Builder *b, BasicBlock *to) {
    emit(b, (Instruction){.kind = GOTO, .target = to});
}
static void cleanup(Builder *b, const Local *storage, const Expr *defer) {
    Cleanup *action = NEW(b->arena, Cleanup, 1);
    *action = (Cleanup){storage, defer, b->cleanup};
    b->cleanup = action;
}
static size_t local(Builder *b, Type type, const char *name) {
    const size_t slot = add_local(b->arena, b->mir, type, name);
    if (b->block) {
        emit(b, (Instruction){.kind = LIVE, .dest = slot});
        cleanup(b, b->mir->last, NULL);
    } else if (slot && needs_drop(type)) {
        cleanup(b, b->mir->last, NULL);
    }
    return slot;
}
static void destroy(Builder *b, size_t slot, const Projection *field) {
    if (b->block) {
        b->mir->has_moves = true;
        BasicBlock *next = fresh(b);
        emit(b, (Instruction){.kind = DESTROY, .dest = slot, .field = field, .target = next});
        place(b, next);
    }
}
static void into(Builder *b, const Expr *expr, size_t dest);
static void unwind(Builder *b, Cleanup *mark) {
    while (b->block && b->cleanup != mark) {
        Cleanup *action = b->cleanup;
        if (!action) {
            abort();
        }
        b->cleanup = action->outer;
        if (action->deferred) {
            into(b, action->deferred, SIZE_MAX);
        } else {
            const Local *l = action->storage;
            if (needs_drop(l->type)) {
                destroy(b, l->slot, NULL);
            }
            if (l->slot > b->parameter_count) {
                emit(b, (Instruction){.kind = DEAD, .dest = l->slot});
            }
        }
    }
    b->cleanup = mark;
}
static Operand in_temp(Builder *b, const Expr *e) {
    const size_t slot = local(b, e->type, NULL);
    into(b, e, slot);
    return (Operand){.type = e->type, .slot = slot, .moving = !copyable(e->type)};
}
static const Binding *place_binding(const Expr *e) {
    if (e->kind == TAKE) {
        e = e->first;
    }
    while (e->kind == PROJECT) {
        e = e->first;
    }
    return e->kind == BINDING ? e->value.binding : NULL;
}
static Operand operand(Builder *b, const Expr *e) {
    if (e->kind == LITERAL) {
        return (Operand){.type = e->type, .slot = SIZE_MAX, .value = e->value.bits};
    }
    if (e->kind == TAKE) {
        b->mir->has_moves = true;
        Operand taken = operand(b, e->first);
        taken.moving = true;
        if (taken.use) {
            taken.use = e;
        }
        return taken;
    }
    if (e->kind == PROJECT) {
        const Operand base = e->first->kind == TAKE ? in_temp(b, e->first) : operand(b, e->first);
        Operand member = project(b->arena, base, e->value.member);
        if (member.use) {
            member.use = e;
        }
        return member;
    }
    if (e->kind == BINDING) {
        return (Operand){.type = e->type, .slot = e->value.binding->slot, .use = e};
    }
    return in_temp(b, e);
}
static bool inert(const Expr *e) {
    return e->kind == LITERAL || place_binding(e) != NULL;
}
static Operand capture(Builder *b, const Expr *e) {
    if (e->kind == TAKE || e->kind == PROJECT || e->kind == BINDING) {
        for (const Expr *next = e->next; next; next = next->next) {
            if (!inert(next) || (e->label && next->label && e->label->index > next->label->index &&
                                 (e->kind == TAKE || next->kind == TAKE))) {
                return in_temp(b, e);
            }
        }
    }
    return operand(b, e);
}

static void conditional(Builder *b, const Expr *test, BasicBlock *no) {
    Cleanup *mark = b->cleanup;
    const Operand value = operand(b, test);
    if (!b->block) {
        return;
    }
    BasicBlock *yes = fresh(b);
    Cleanup *temps = b->cleanup;
    BasicBlock *clean = temps != mark ? fresh(b) : no;
    emit(b, (Instruction){.kind = SWITCH, .left = value, .target = clean, .other = yes});
    if (clean != no) {
        place(b, clean);
        unwind(b, mark);
        jump(b, no);
    }
    place(b, yes);
    b->cleanup = temps;
    unwind(b, mark);
}

static void branch(Builder *b, const Expr *expr, size_t dest) {
    const Expr *test = expr->first, *then = test->next, *otherwise = then->next;
    BasicBlock *no = fresh(b);
    conditional(b, test, no);
    if (!b->block) {
        return;
    }
    Cleanup *mark = b->cleanup;
    into(b, then, otherwise ? dest : SIZE_MAX);
    BasicBlock *join = otherwise ? fresh(b) : no;
    const bool through = b->block != NULL;
    jump(b, join);
    b->cleanup = mark;
    place(b, no);
    if (otherwise) {
        into(b, otherwise, dest);
        const bool falls = b->block != NULL;
        jump(b, join);
        if (through || falls) {
            place(b, join);
        }
        b->cleanup = mark;
    }
}
static void loop_body(Builder *b, const Expr *expr) {
    Loop *outer = b->loop;
    Loop loop = {fresh(b), fresh(b), b->cleanup};
    jump(b, loop.head);
    place(b, loop.head);
    const Expr *body = expr->first;
    if (expr->kind == WHILE) {
        conditional(b, body, loop.exit);
        if (!b->block) {
            b->cleanup = loop.mark;
            return;
        }
        body = body->next;
    }
    if (b->block) {
        b->loop = &loop;
        into(b, body, SIZE_MAX);
    }
    jump(b, loop.head);
    b->loop = outer;
    b->cleanup = loop.mark;
    if (expr->type.kind != NEVER) {
        place(b, loop.exit);
    }
}
static void binary(Builder *b, const Expr *expr, size_t dest) {
    const Expr *lhs = expr->first, *rhs = lhs->next;
    Tag op = expr->value.op;
    if (op == V_AND || op == V_OR) {
        if (dest == SIZE_MAX) {
            dest = local(b, expr->type, NULL);
        }
        into(b, lhs, dest);
        if (!b->block) {
            return;
        }
        BasicBlock *right = fresh(b), *end = fresh(b);
        emit(b, (Instruction){.kind = SWITCH,
                              .left = {.type = expr->type, .slot = dest},
                              .target = op == V_AND ? end : right,
                              .other = op == V_OR ? end : right});
        place(b, right);
        Cleanup *mark = b->cleanup;
        into(b, rhs, dest);
        unwind(b, mark);
        jump(b, end);
        place(b, end);
        return;
    }
    const Projection *field = NULL;
    if (op >= V_ASSIGN) {
        const Operand target = operand(b, lhs);
        dest = target.slot;
        field = target.field;
        if (op == V_ASSIGN) {
            const Binding *source = place_binding(rhs);
            const bool drop = needs_drop(lhs->type);
            const Operand value =
                drop && (!source || source->slot == dest) ? in_temp(b, rhs) : operand(b, rhs);
            if (drop) {
                destroy(b, dest, field);
            }
            emit(b, (Instruction){
                        .kind = COPY, .left = value, .dest = dest, .field = field, .at = expr});
            return;
        }
        op = assignment_op(op);
    }
    const Operand a = capture(b, lhs);
    const Operand other = operand(b, rhs);
    emit(b, (Instruction){.kind = CALCULATE,
                          .at = expr,
                          .left = a,
                          .right = other,
                          .dest = dest,
                          .field = field,
                          .op = op});
}

static void bind_storage(Builder *b, const Expr *shape, Cleanup *oldest_defer) {
    if (shape->kind == WILD) {
        return;
    }
    if (shape->kind == TUPLE) {
        for (const Expr *item = shape->first; item; item = item->next) {
            bind_storage(b, item, oldest_defer);
        }
        return;
    }
    Binding *binding = shape->value.binding;
    binding->slot = local(b, binding->type, binding->name);
    // All locals outlive every deferred call in their own block.
    if (oldest_defer) {
        Cleanup *storage = b->cleanup;
        b->cleanup = storage->outer;
        storage->outer = oldest_defer->outer;
        oldest_defer->outer = storage;
    }
}
static void unpack(Builder *b, const Expr *shape, Operand value) {
    if (shape->kind == BINDING) {
        emit(b, (Instruction){.kind = COPY, .dest = shape->value.binding->slot, .left = value});
        return;
    }
    for (const Expr *item = shape->first; item; item = item->next) {
        unpack(b, item, project(b->arena, value, item->label));
    }
}
static void into(Builder *b, const Expr *expr, size_t dest) {
    if (!b->block) {
        return;
    }
    const Expr *arg = expr->first;
    switch (expr->kind) {
    case BLOCK: {
        Cleanup *outer = b->cleanup;
        Cleanup *oldest_defer = NULL;
        for (const Expr *stmt = arg; stmt && b->block; stmt = stmt->next) {
            if (stmt->kind == DEFER) {
                cleanup(b, NULL, stmt->first);
                if (!oldest_defer) {
                    oldest_defer = b->cleanup;
                }
                continue;
            }
            Cleanup *mark = b->cleanup;
            if (stmt->kind == LET || stmt->kind == UNPACK) {
                bind_storage(b, stmt->kind == LET ? stmt : stmt->first, oldest_defer);
                mark = b->cleanup;
                if (stmt->kind == LET) {
                    into(b, stmt->first, stmt->value.binding->slot);
                } else {
                    const Expr *source = stmt->first->next;
                    Operand value;
                    if (source->kind == TAKE) {
                        // A move gives away even fields omitted by the pattern.
                        const size_t slot = local(b, source->type, NULL);
                        into(b, source, slot);
                        value = (Operand){.slot = slot, .type = source->type};
                    } else {
                        value = operand(b, source);
                    }
                    unpack(b, stmt->first, value);
                    if (b->block) {
                        BasicBlock *next = fresh(b);
                        jump(b, next);
                        place(b, next);
                    }
                }
            } else {
                into(b, stmt, stmt->next ? SIZE_MAX : dest);
            }
            if (b->block) {
                unwind(b, mark);
            }
        }
        if (b->block) {
            unwind(b, outer);
        } else {
            b->cleanup = outer;
        }
        break;
    }
    case CALL: {
        const Function *callee = expr->value.callee;
        Operand *args = NEW(b->arena, Operand, callee->arity);
        for (size_t i = 0; i < callee->arity; i++, arg = arg->next) {
            args[i] = capture(b, arg);
        }
        if (!b->block) {
            return;
        }
        if (dest == SIZE_MAX) {
            dest = local(b, expr->type, NULL);
        }
        BasicBlock *next = fresh(b);
        emit(b, (Instruction){.kind = INVOKE,
                              .dest = dest,
                              .callee = expr->value.callee,
                              .args = args,
                              .target = next,
                              .at = expr});
        place(b, next);
        if (expr->type.kind == NEVER) {
            jump(b, next);
        }
        break;
    }
    case BUILTIN: {
        Instruction op = {.kind = INTRINSIC, .at = expr, .dest = dest};
        op.left = capture(b, arg);
        if (arg->next) {
            op.right = capture(b, arg->next);
            if (arg->next->next) {
                op.third = operand(b, arg->next->next);
            }
        }
        emit(b, op);
        break;
    }
    case UNARY: {
        const Operand value = operand(b, arg);
        emit(b,
             (Instruction){
                 .kind = CALCULATE, .at = expr, .op = expr->value.op, .left = value, .dest = dest});
        break;
    }
    case BINARY:
        binary(b, expr, dest);
        break;
    case STRUCT:
    case TUPLE: {
        if (dest == SIZE_MAX) {
            dest = local(b, expr->type, NULL);
        }
        Operand *args = NEW(b->arena, Operand, expr->type.record->count);
        for (const Expr *item = arg; item; item = item->next) {
            args[item->label->index] = capture(b, item);
        }
        emit(b, (Instruction){.kind = ASSEMBLE, .at = expr, .args = args, .dest = dest});
        break;
    }
    case PROJECT:
    case LITERAL:
    case TAKE:
    case BINDING:
        if (expr->kind == PROJECT && dest == SIZE_MAX) {
            dest = local(b, expr->type, NULL);
        }
        if (dest != SIZE_MAX && (expr->type.kind != UNIT || expr->kind != LITERAL)) {
            const Operand value = operand(b, expr);
            emit(b, (Instruction){.kind = COPY, .dest = dest, .left = value});
        }
        break;
    case DROP:
        if (arg->kind == TAKE) {
            const size_t slot = local(b, arg->type, NULL);
            into(b, arg, slot);
        } else {
            into(b, arg, SIZE_MAX);
        }
        break;
    case IF:
        branch(b, expr, dest);
        break;
    case LOOP:
    case WHILE:
        loop_body(b, expr);
        break;
    case BREAK:
    case CONTINUE: {
        Loop *loop = b->loop;
        if (!loop) {
            abort();
        }
        unwind(b, loop->mark);
        jump(b, expr->kind == BREAK ? loop->exit : loop->head);
        break;
    }
    case RETURN:
        if (arg) {
            into(b, arg, 0);
        }
        unwind(b, NULL);
        emit(b, (Instruction){.kind = RET});
        break;
    case LET:
    case UNPACK:
    case WILD:
    case DEFER:
        abort();
    }
}

void lower(Checked *checked) {
    for (Function *f = checked->functions; f; f = f->next) {
        if (!f->body) {
            continue;
        }
        Arena *arena = checked->program->arena;
        f->mir = NEW(arena, Mir, 1);
        *f->mir = (Mir){0};
        Builder b = {.arena = arena, .mir = f->mir, .parameter_count = f->arity};
        local(&b, f->result, NULL);
        for (size_t i = 0; i < f->arity; i++) {
            local(&b, f->params[i].type, f->params[i].name);
        }
        place(&b, fresh(&b));
        into(&b, f->body, 0);
        unwind(&b, NULL);
        emit(&b, (Instruction){.kind = RET});
    }
}
