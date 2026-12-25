#include "check.h"
#include "condition.h"
#include "instance.h"
#include "lower.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

static Operand literal_text(Builder *b, const Expr *call, Type type, Text text) {
    Expr *e = NEW(b->arena, Expr, 1);
    *e = (Expr){.node = call->node, .kind = LITERAL, .type = type, .value.text = text};
    return operand(b, e);
}
static Operand panic_place(Builder *b, const Expr *call, Type type) {
    Buffer text = {.arena = b->arena};
    write_location(&text, b->function, call);
    write_string(&text, ": panic: ");
    return literal_text(b, call, type, (Text){text.data, text.length});
}
static Operand lent_copy(Builder *b, const Expr *call, Expr *source, Operand side) {
    const size_t copy = local(b, side.type, NULL);
    emit(b, (Instruction){.kind = COPY, .left = side, .dest = copy, .at = call});
    const Type ref = reference_to(b->arena, SHARED_REF, side.type);
    const size_t slot = local(b, ref, NULL);
    Expr *at = NEW(b->arena, Expr, 1);
    *at = (Expr){.kind = BORROW, .type = ref, .node = call->node, .first = source};
    emit(b,
         (Instruction){
             .kind = ADDRESS, .left = {.type = side.type, .slot = copy}, .dest = slot, .at = at});
    return (Operand){.type = ref, .slot = slot};
}
static Operand shown_side(Builder *b, const Expr *call, Expr *source, Operand side, Type target) {
    const bool lent = call->first->kind == CALL;
    const Type compared = lent ? *side.type.element : side.type;
    const bool need_ref = !lent || unsized(compared);
    const Type shown = need_ref ? side.type : compared;
    if (need_ref) {
        side = lent_copy(b, call, source, side);
    }
    Trait *show = target.element->dynamic->trait;
    Bound goal = {.trait = show, .args = fresh_arguments(b->arena, show->generics)};
    goal.args.args[0].type = shown;
    if (select_impl(b->arena, &goal).kind == MISSING) {
        const char *name = combine(b->arena, "`", compared.name, "`, which has no `Show`");
        const Type str = reference_to(b->arena, SHARED_REF, primitive("Str"));
        side = lent_copy(b, call, source, literal_text(b, call, str, (Text){name, strlen(name)}));
    }
    const size_t slot = local(b, target, NULL);
    Expr *at = NEW(b->arena, Expr, 1);
    *at = (Expr){.kind = ERASE, .type = target, .node = call->node, .first = source};
    emit(b, (Instruction){.kind = ERASE_TYPE, .left = side, .dest = slot, .at = at});
    return (Operand){.type = target, .slot = slot};
}
bool lower_comparison_assertion(Builder *b, const Expr *call) {
    const Expr *cond = call->first;
    if ((cond->kind != BINARY && cond->kind != CALL) || cond->node->kind != N_BINARY) {
        return false;
    }
    const Tag op = tag_of(cond->node, R_OP);
    const Item *item = b->checked->lang.items[LI_ASSERT_FAILED_AT];
    if (!item || op < V_EQ || op > V_GE) {
        return false;
    }
    Function *fail = item->value.function;
    if (fail->invalid || fail->arity != 4 || !reference(fail->params[2].type) ||
        fail->params[2].type.element->kind != DYN_TYPE) {
        return false;
    }
    Expr *left = cond->first, *right = left->next;
    const size_t holds = local(b, cond->type, NULL);
    Operand *sides = NULL;
    if (left->kind == TAKE || right->kind == TAKE) {
        sides = NEW(b->arena, Operand, 2);
        sides[0] = in_temp(b, left);
        sides[1] = in_temp(b, right);
    } else {
        sides = call_arguments(b, left, 2, NO_INTRINSIC);
    }
    if (!b->block) {
        return true;
    }
    if (cond->kind == BINARY) {
        emit(b, (Instruction){.kind = CALCULATE,
                              .op = op,
                              .at = cond,
                              .dest = holds,
                              .left = sides[0],
                              .right = sides[1]});
    } else {
        BasicBlock *next = fresh(b);
        emit(b, (Instruction){.kind = INVOKE,
                              .at = cond,
                              .dest = holds,
                              .arity = 2,
                              .args = sides,
                              .callee = cond->value.callee,
                              .target = next});
        place(b, next);
    }
    BasicBlock *failure = fresh(b), *next = fresh(b);
    emit(b, (Instruction){.kind = SWITCH,
                          .at = call,
                          .left = {.slot = holds, .type = cond->type},
                          .target = failure,
                          .other = next});
    place(b, failure);
    Cleanup *mark = b->cleanup;
    static const char *const operators[] = {"==", "!=", "<", "<=", ">", ">="};
    const char *name = operators[op - V_EQ];
    Operand *args = NEW(b->arena, Operand, 4);
    args[0] = panic_place(b, call, fail->params[0].type);
    args[1] = literal_text(b, call, fail->params[1].type, (Text){name, strlen(name)});
    args[2] = shown_side(b, call, left, sides[0], fail->params[2].type);
    args[3] = shown_side(b, call, right, sides[1], fail->params[3].type);
    const size_t result = local(b, fail->result, NULL);
    BasicBlock *after = fresh(b);
    emit(b, (Instruction){.kind = INVOKE,
                          .at = call,
                          .dest = result,
                          .callee = fail,
                          .args = args,
                          .arity = 4,
                          .target = after});
    place(b, after);
    unwind(b, mark);
    jump(b, next);
    place(b, next);
    return true;
}
static void assert_true(Builder *b, const Expr *at, Operand value, Trap trap) {
    BasicBlock *after = fresh(b);
    emit(b, (Instruction){
                .kind = ASSERT_VALUE, .at = at, .left = value, .target = after, .trap = trap});
    place(b, after);
    if (at->type.kind == NEVER) {
        stop_after_never(b);
    }
}
static Operand core_files(Builder *b, const Expr *call) {
    const Package *core = b->checked->program->core;
    const Type text = *call->type.element->element;
    size_t count = core ? 2U : 0U;
    for (const Module *m = core ? core->modules : NULL; m; m = m->next) {
        count += 2;
    }
    Expr *files = NEW(b->arena, Expr, count);
    const Module *module = core ? core->modules : NULL;
    for (size_t j = 0; j < count; j += 2) {
        const char *name = j ? combine(b->arena, "src/", module->name, ".hype") : "package.hype";
        const Text source = j ? module->syntax.file.text : core->manifest.syntax.file.text;
        files[j] = (Expr){.kind = LITERAL,
                          .node = call->node,
                          .type = text,
                          .value.text = {name, strlen(name)},
                          .next = &files[j + 1]};
        files[j + 1] = (Expr){.kind = LITERAL,
                              .node = call->node,
                              .type = text,
                              .value.text = source,
                              .next = j + 2 < count ? &files[j + 2] : NULL};
        if (j) {
            module = module->next;
        }
    }
    const Argument length = {.type = primitive("usize"), .bits = count};
    Expr *items = NEW(b->arena, Expr, 4);
    items[0] = (Expr){.kind = ARRAY,
                      .type = array_of(b->arena, text, length),
                      .node = call->node,
                      .first = count ? files : NULL};
    items[1] = (Expr){.kind = BORROW,
                      .type = reference_to(b->arena, SHARED_REF, items[0].type),
                      .node = call->node,
                      .first = items};
    items[2] = (Expr){.kind = UNSIZE, .type = call->type, .node = call->node, .first = &items[1]};
    const Type ref = reference_to(b->arena, SHARED_REF, call->type);
    items[3] = (Expr){.kind = BORROW, .type = ref, .node = call->node, .first = &items[2]};
    const size_t slot = local(b, ref, NULL);
    emit(b, (Instruction){.kind = ADDRESS,
                          .at = &items[3],
                          .dest = slot,
                          .left = {.type = call->type, .slot = SIZE_MAX},
                          .constant = promote(b->checked, &items[2])});
    return pointed_to(b->arena, (Operand){.type = ref, .slot = slot});
}
bool lower_primitive(Builder *b, const Expr *expr, size_t dest, Operand *args) {
    const Function *f = expr->value.callee;
    const Intrinsic op = f->intrinsic;
    Instruction i = {.at = expr, .dest = dest};
    if (f->arity) {
        i.left = args[0];
    }
    switch (op) {
    case CORE_FILES:
        i.kind = COPY;
        i.left = core_files(b, expr);
        break;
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
        i.constant = op == SIZE_OF ? TABLE_SIZE : TABLE_ALIGNMENT;
        i.left = (Operand){.type = f->generics.args[0].type, .slot = SIZE_MAX};
        break;
    case PTR_ADD:
    case PTR_SUB:
    case PTR_DISTANCE:
        i.kind = OFFSET;
        i.right = args[1];
        break;
    case FROM_PARTS:
    case FROM_PARTS_MUT:
        i.kind = MAKE_SLICE;
        i.right = args[1];
        break;
    case PTR_CAST:
    case PTR_CAST_MUT:
    case PTR_ADDRESS:
    case FROM_ADDRESS:
        i.kind = CAST;
        if (layout_of(expr->type).size < layout_of(i.left.type).size) {
            i.left.type = primitive("usize");
        }
        break;
    case SLICE_PTR:
    case SLICE_MUT_PTR:
    case STR_BYTES:
    case STR_FROM_BYTES:
        i.kind = CAST;
        i.left.moving = false;
        if (layout_of(expr->type).size < layout_of(i.left.type).size) {
            i.left.type = primitive("usize");
        }
        break;
    case VALUE_SIZE:
    case VALUE_ALIGN:
        i.constant = op == VALUE_SIZE ? TABLE_SIZE : TABLE_ALIGNMENT;
        measure_pointee(&i);
        break;
    case SEQ_LEN:
        i.kind = LENGTH;
        i.left = pointed_to(b->arena, i.left);
        break;
    case PTR_READ:
        i.kind = COPY;
        i.left = pointed_to(b->arena, i.left);
        break;
    case PTR_DROP:
        destroy(b, pointed_to(b->arena, i.left), expr);
        return true;
    case PTR_WRITE: {
        const Operand target = pointed_to(b->arena, i.left);
        i = (Instruction){
            .kind = COPY, .dest = target.slot, .field = target.field, .left = args[1], .at = expr};
        break;
    }
    case PANIC_END:
    case OUT_OF_MEMORY:
    case UNREACHABLE_CODE:
    case NOT_IMPLEMENTED: {
        const Trap trap = op == PANIC_END          ? FINISH_PANIC
                          : op == OUT_OF_MEMORY    ? ALLOC_FAILED
                          : op == UNREACHABLE_CODE ? REACHED_UNREACHABLE
                                                   : UNIMPLEMENTED;
        assert_true(b, expr, (Operand){.type = primitive("bool"), .slot = SIZE_MAX}, trap);
        return true;
    }
    case FORGET: {
        const size_t slot = add_local(b->arena, b->mir, i.left.type, NULL);
        emit(b, (Instruction){.kind = LIVE, .dest = slot});
        emit(b, (Instruction){.kind = COPY, .left = i.left, .dest = slot, .at = expr});
        emit(b, (Instruction){.kind = DEAD, .dest = slot});
        return true;
    }
    case PANIC: {
        const Item *item = b->checked->lang.items[LI_PANIC_AT];
        if (!item) {
            return false;
        }
        Function *panic = item->value.function;
        signature(b->checked, panic);
        if (panic->invalid || panic->arity != 2) {
            return false;
        }
        Operand *params = NEW(b->arena, Operand, 2);
        params[0] = panic_place(b, expr, panic->params[0].type);
        params[1] = i.left;
        BasicBlock *next = fresh(b);
        emit(b, (Instruction){.kind = INVOKE,
                              .dest = dest,
                              .at = expr,
                              .args = params,
                              .arity = 2,
                              .callee = panic,
                              .target = next});
        place(b, next);
        stop_after_never(b);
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
void measure_pointee(Instruction *i) {
    assert(i->left.type.element);
    const Type pointee = *i->left.type.element;
    if (unsized(pointee)) {
        i->kind = DYNAMIC_LAYOUT;
    } else {
        i->kind = QUERY_LAYOUT;
        i->left = (Operand){.type = pointee, .slot = SIZE_MAX};
    }
}
LayoutQuery value_layout(const Instruction *i) {
    const Type value = *i->left.type.element;
    if (value.kind == DYN_TYPE || value.kind == FUNCTION_TYPE) {
        return (LayoutQuery){.kind = TABLE_LAYOUT};
    }
    const bool size = i->constant == TABLE_SIZE;
    const Layout layout = layout_of(value.kind == SLICE_TYPE ? *value.element : value);
    if (size && (value.kind == STR_TYPE || value.kind == SLICE_TYPE)) {
        return (LayoutQuery){.kind = SLICE_SIZE, .bytes = value.kind == STR_TYPE ? 1 : layout.size};
    }
    return (LayoutQuery){.kind = FIXED_LAYOUT, .bytes = size ? layout.size : layout.alignment};
}
size_t layout_value(const Instruction *i) {
    const Layout layout = layout_of(i->left.type);
    return i->constant == TABLE_SIZE ? layout.size : layout.alignment;
}
