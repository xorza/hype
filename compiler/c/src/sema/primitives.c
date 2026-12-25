#include "condition.h"
#include "lower.h"
#include <assert.h>

static void assert_true(Builder *b, const Expr *at, Operand value, Trap trap) {
    BasicBlock *after = fresh(b);
    emit(b, (Instruction){
                .kind = ASSERT_VALUE, .at = at, .left = value, .target = after, .trap = trap});
    place(b, after);
    if (at->type.kind == NEVER) {
        jump(b, after);
    }
}
bool lower_primitive(Builder *b, const Expr *expr, size_t dest, Operand *args) {
    const Function *f = expr->value.callee;
    const Intrinsic op = f->intrinsic;
    Instruction i = {.at = expr, .dest = dest};
    if (f->arity) {
        i.left = args[0];
    }
    switch (op) {
    case TARGET_OS:
    case TARGET_ARCH: {
        const Target target = b->checked->program->target;
        const char *name = op == TARGET_OS ? os_variant(target.os) : arch_variant(target.arch);
        const Variant *variant = variant_named(expr->type.record, name);
        assert(variant && !variant->count);
        Expr *value = NEW(b->arena, Expr, 1);
        *value = (Expr){
            .kind = VARIANT, .node = expr->node, .type = expr->type, .value.variant = variant};
        into(b, value, dest);
        return true;
    }
    case ARRAY_FILLED:
        i.kind = REPEAT_VALUE;
        break;
    case SIZE_OF:
    case ALIGN_OF:
        i.kind = QUERY_LAYOUT;
        i.left = (Operand){.type = f->generics.args[0].type, .slot = SIZE_MAX};
        break;
    case PTR_ADD:
    case PTR_SUB:
    case PTR_DISTANCE:
        i.kind = OFFSET;
        i.right = args[1];
        break;
    case PTR_CAST:
    case PTR_CAST_MUT:
    case PTR_ADDRESS:
    case FROM_ADDRESS:
    case SLICE_PTR:
    case SLICE_MUT_PTR:
        i.kind = CAST;
        if (layout_of(expr->type).size < layout_of(i.left.type).size) {
            i.left.type = primitive("usize");
        }
        break;
    case STR_BYTES:
    case STR_FROM_BYTES:
        i.kind = CAST;
        break;
    case SEQ_LEN:
        i.kind = LENGTH;
        i.left = pointed_to(b->arena, i.left);
        break;
    case PTR_READ:
        i.kind = COPY;
        i.left = pointed_to(b->arena, i.left);
        break;
    case PTR_WRITE: {
        const Operand target = pointed_to(b->arena, i.left);
        i = (Instruction){
            .kind = COPY, .dest = target.slot, .field = target.field, .left = args[1], .at = expr};
        break;
    }
    case OUT_OF_MEMORY:
    case UNREACHABLE_CODE:
    case NOT_IMPLEMENTED: {
        const Trap trap = op == OUT_OF_MEMORY      ? ALLOC_FAILED
                          : op == UNREACHABLE_CODE ? REACHED_UNREACHABLE
                                                   : UNIMPLEMENTED;
        assert_true(b, expr, (Operand){.type = primitive("bool"), .slot = SIZE_MAX}, trap);
        return true;
    }
    case ASSERT_TRUE:
        assert_true(b, expr, i.left, ASSERT_FAILED);
        return true;
    default:
        return false;
    }
    emit(b, i);
    return true;
}
size_t layout_value(const Instruction *i) {
    const Layout layout = layout_of(i->left.type);
    return i->at->value.callee->intrinsic == SIZE_OF ? layout.size : layout.alignment;
}
