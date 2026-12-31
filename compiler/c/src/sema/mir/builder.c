#include "builder.h"
#include "base/arena.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include <assert.h>
#include <stdlib.h>

BasicBlock *fresh(Builder *b) {
    BasicBlock *block = NEW(b->storage, BasicBlock, 1);
    *block = (BasicBlock){.id = SIZE_MAX};
    return block;
}
void place(Builder *b, BasicBlock *block) {
    assert(block->id == SIZE_MAX);
    append_block(b->mir, block);
    b->block = block;
}
void emit(Builder *b, Instruction value) {
    assert(b->block);
    if (!value.at) {
        value.at = b->at;
    }
    if (value.at) {
        assert(value.at->node);
    }
    if (value.kind >= COPY && value.kind <= INVOKE) {
        assert(value.dest != SIZE_MAX);
    }
    // A reference that is used past a value is told of where the value ends.
    if (value.kind == DEAD) {
        assert(value.at);
    }
    make_instruction(b->storage, b->block, value);
    if (value.kind >= INVOKE) {
        b->block = NULL;
    }
}
void emit_switch(Builder *b, Operand key, const SwitchCase *cases, size_t count,
                 BasicBlock *other) {
    assert(b->block);
    make_switch(b->storage, b->block, key, cases, count, other);
    b->block = NULL;
}
void branch(Builder *b, Operand key, uint64_t value, BasicBlock *yes, BasicBlock *no) {
    emit_switch(b, key, &(SwitchCase){.value = value, .target = yes}, 1, no);
}
void jump(Builder *b, BasicBlock *to) {
    emit(b, (Instruction){.kind = GOTO, .target = to});
}
Operand temporary(Builder *b, Type type) {
    return (Operand){.type = type, .slot = add_local(b->storage, b->mir, type, NULL)};
}
Operand *one_argument(Builder *b, Operand value) {
    Operand *arg = NEW(b->storage, Operand, 1);
    *arg = value;
    return arg;
}
void emit_copy(Builder *b, Operand dest, Operand source) {
    emit(b,
         (Instruction){.kind = COPY, .dest = dest.slot, .field = dest.field, .args = &source});
}
void emit_loan(Builder *b, Operand dest, Operand source) {
    assert(!dest.field);
    emit(b, (Instruction){
                .kind = ADDRESS, .dest = dest.slot, .args = &source, .type = dest.type});
}
void emit_call(Builder *b, Function *callee, Operand *args, size_t dest, BasicBlock *next) {
    emit(b, (Instruction){.kind = INVOKE,
                          .dest = dest,
                          .args = args,
                          .arg_count = callee->arity,
                          .target = next,
                          .data.call.callee = callee});
}
void emit_end(Builder *b, Operand value, BasicBlock *next) {
    emit(b, (Instruction){.kind = DESTROY,
                          .type = value.type,
                          .dest = value.slot,
                          .field = value.field,
                          .target = next});
}
