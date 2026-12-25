#include "instance.h"
#include "lower.h"
#include "traits.h"
#include <assert.h>

static BasicBlock *end_value(Builder *b, Operand value, BasicBlock *next);

static Operand temporary(Builder *b, Type type) {
    const size_t slot = add_local(b->arena, b->mir, type, NULL);
    return (Operand){.type = type, .slot = slot};
}
static Operand count(size_t value) {
    return (Operand){.type = primitive("usize"), .slot = SIZE_MAX, .value = value};
}
static BasicBlock *end_elements(Builder *b, Operand values, BasicBlock *next) {
    const Type sequence = values.type;
    const Type element = *sequence.element;
    if (!may_destroy(element) || (sequence.kind == ARRAY_TYPE && !sequence.count)) {
        return next;
    }
    Operand limit =
        sequence.kind == ARRAY_TYPE ? count(sequence.count) : temporary(b, primitive("usize"));
    const Operand index = temporary(b, primitive("usize"));
    const Operand more = temporary(b, primitive("bool"));
    BasicBlock *test = fresh(b), *advance = fresh(b);
    place(b, test);
    emit(b, (Instruction){.kind = CALCULATE,
                          .op = V_LT,
                          .dest = more.slot,
                          .left = index,
                          .right = limit,
                          .at = b->scope});
    Instruction *branch =
        emit(b, (Instruction){.kind = SWITCH, .left = more, .other = next, .case_value = 1});
    place(b, advance);
    emit(b, (Instruction){.kind = CALCULATE,
                          .op = V_ADD,
                          .dest = index.slot,
                          .left = index,
                          .right = count(1),
                          .at = b->scope});
    jump(b, test);
    Projection *at = NEW(b->arena, Projection, 1);
    *at = (Projection){
        .kind = INDEX_PATH, .container = sequence, .start = index.slot, .parent = values.field};
    branch->target =
        end_value(b, (Operand){.type = element, .slot = values.slot, .field = at}, advance);
    BasicBlock *first = fresh(b);
    place(b, first);
    emit(b, (Instruction){.kind = COPY, .dest = index.slot, .left = count(0)});
    jump(b, test);
    if (sequence.kind == SLICE_TYPE) {
        BasicBlock *read = fresh(b);
        place(b, read);
        emit(b, (Instruction){.kind = LENGTH, .dest = limit.slot, .left = values});
        jump(b, first);
        first = read;
    }
    return first;
}
static BasicBlock *end_fields(Builder *b, Operand value, size_t start, size_t length,
                              BasicBlock *next) {
    const Member *fields = value.type.record->members;
    for (size_t j = start + length; j > start; j--) {
        const Member *field = &fields[j - 1];
        if (may_destroy(field->type)) {
            Operand part = project(b->arena, value, field);
            part.moving = false;
            next = end_value(b, part, next);
        }
    }
    return next;
}
static BasicBlock *end_variant(Builder *b, Operand value, BasicBlock *next) {
    const Record *r = value.type.record;
    BasicBlock *first = next;
    Operand tag = {0};
    for (size_t j = r->variant_count; j > 0; --j) {
        const Variant *v = &r->variants[j - 1];
        BasicBlock *then = end_fields(b, value, v->start, v->count, next);
        if (then == next) {
            continue;
        }
        if (first == next) {
            tag = temporary(b, tag_type(r));
        }
        BasicBlock *test = fresh(b);
        place(b, test);
        emit(b, (Instruction){.kind = SWITCH,
                              .left = tag,
                              .case_value = v->index,
                              .target = then,
                              .other = first});
        first = test;
    }
    if (first != next) {
        Instruction *read = NEW(b->arena, Instruction, 1);
        *read = (Instruction){.kind = DISCRIMINANT,
                              .left = value,
                              .dest = tag.slot,
                              .next = first->first,
                              .at = b->scope};
        first->first = read;
    }
    return first;
}
static Function *destructor(Builder *b, Type type) {
    const Item *item = b->checked->lang.items[LI_DESTROY];
    if (!item || !has_destructor(type)) {
        return NULL;
    }
    Trait *trait = item->value.trait;
    if (!trait || trait->generics.count != 1) {
        return NULL;
    }
    Argument arg = {.type = type};
    const Bound goal = {.trait = trait,
                        .args = {.params = trait->generics.params, .args = &arg, .count = 1}};
    const Selection found = select_impl(b->arena, &goal);
    if (!found.impl) {
        return NULL;
    }
    Function *method = named_method(found.impl->methods, "destroy");
    if (!method) {
        return NULL;
    }
    signature(b->checked, method);
    if (method->invalid || method->arity != 1 || method->params[0].type.kind != MUT_REF ||
        method->result.kind != UNIT || method->generics.count != found.args.count) {
        return NULL;
    }
    return function_instance(b->arena, method, found.args);
}
static BasicBlock *end_value(Builder *b, Operand value, BasicBlock *next) {
    const Type type = value.type;
    if (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE) {
        return end_elements(b, value, next);
    }
    if (type.kind == DYN_TYPE || type.kind == FUNCTION_TYPE) {
        BasicBlock *first = fresh(b);
        place(b, first);
        Operand *arg = NEW(b->arena, Operand, 1);
        if (value.field && value.field->kind == DEREF_PATH) {
            value.field = value.field->parent;
            value.type = reference_to(b->arena, MUT_PTR, value.type);
        }
        *arg = value;
        Function *method = b->checked->lang.items[LI_DESTROY]->value.trait->methods;
        signature(b->checked, method);
        const Operand dest = temporary(b, method->result);
        emit(b, (Instruction){.kind = INVOKE,
                              .callee = method,
                              .method_slot = TABLE_DROP,
                              .args = arg,
                              .arity = 1,
                              .dest = dest.slot,
                              .target = next,
                              .at = b->scope});
        return first;
    }
    if (!type.record) {
        return next;
    }
    next = type.kind == ENUM_TYPE ? end_variant(b, value, next)
                                  : end_fields(b, value, 0, type.record->count, next);
    Function *method = destructor(b, type);
    if (!method) {
        return next;
    }
    BasicBlock *first = fresh(b);
    place(b, first);
    const Type ref = method->params[0].type;
    Operand *arg = NEW(b->arena, Operand, 1);
    *arg = temporary(b, ref);
    arg->moving = true;
    Expr *borrow = NEW(b->arena, Expr, 1);
    *borrow = (Expr){.node = b->scope->node, .kind = BORROW, .type = ref};
    emit(b, (Instruction){.kind = ADDRESS, .left = value, .at = borrow, .dest = arg->slot});
    const Operand dest = temporary(b, method->result);
    emit(b, (Instruction){.kind = INVOKE,
                          .callee = method,
                          .args = arg,
                          .arity = 1,
                          .at = borrow,
                          .dest = dest.slot,
                          .target = next});
    return first;
}
static void lower_layout(Builder *b, BasicBlock *block, Instruction *call) {
    const Type value = *call->args[0].type.element;
    const bool size = call->callee->intrinsic == VALUE_SIZE;
    const Layout layout = layout_of(value.kind == SLICE_TYPE ? *value.element : value);
    const Expr *at = call->at;
    const size_t dest = call->dest;
    BasicBlock *next = call->target;
    b->block = block;
    if (value.kind == DYN_TYPE || value.kind == FUNCTION_TYPE) {
        *call = (Instruction){.kind = DYNAMIC_LAYOUT,
                              .left = call->args[0],
                              .at = at,
                              .dest = dest,
                              .constant = size ? TABLE_SIZE : TABLE_ALIGNMENT};
    } else if (size && (value.kind == SLICE_TYPE || value.kind == STR_TYPE)) {
        const Operand items = pointed_to(b->arena, call->args[0]);
        *call = (Instruction){.kind = LENGTH, .left = items, .at = at, .dest = dest};
        if (value.kind == SLICE_TYPE && layout.size != 1) {
            const Operand length = {.type = primitive("usize"), .slot = dest};
            emit(b, (Instruction){.kind = CALCULATE,
                                  .op = V_MUL,
                                  .dest = dest,
                                  .left = length,
                                  .right = count(layout.size),
                                  .at = at});
        }
    } else {
        *call = (Instruction){.kind = COPY,
                              .left = count(size ? layout.size : layout.alignment),
                              .at = at,
                              .dest = dest};
    }
    jump(b, next);
}
BasicBlock *expand_destructors(Checked *checked, Function *f) {
    Mir *mir = f->mir;
    Builder b = {.arena = checked->program->arena, .checked = checked, .function = f, .mir = mir};
    b.scope = f->body;
    if (!b.scope) {
        Expr *source = NEW(b.arena, Expr, 1);
        *source = (Expr){.kind = BLOCK, .node = f->node, .type = f->result};
        b.scope = source;
    }
    BasicBlock *last = mir->end;
    for (BasicBlock *block = mir->blocks; block; block = block->next) {
        Instruction *i = block->last;
        if (i->kind == DESTROY && checked->lang.items[LI_DESTROY] && may_destroy(i->left.type)) {
            const Operand value = {.type = i->left.type, .field = i->field, .slot = i->dest};
            BasicBlock *first = end_value(&b, value, i->target);
            *i = (Instruction){.kind = GOTO, .target = first};
        } else if (i->kind == INVOKE && i->callee) {
            const Intrinsic op = i->callee->intrinsic;
            if (op == PTR_DROP) {
                const Operand value = pointed_to(b.arena, i->args[0]);
                BasicBlock *first = end_value(&b, value, i->target);
                *i = (Instruction){.kind = GOTO, .target = first};
            } else if (op == VALUE_SIZE || op == VALUE_ALIGN) {
                lower_layout(&b, block, i);
            }
        }
        if (block == last) {
            break;
        }
    }
    return last->next;
}
Function *drop_method(Checked *checked, const Function *caller, const Expr *at, Type owner) {
    for (const VTable *table = checked->tables; table; table = table->next) {
        if (same_type(table->owner, owner)) {
            return table->methods[TABLE_DROP];
        }
    }
    Arena *arena = checked->program->arena;
    Function *drop = NEW(arena, Function, 1);
    *drop = (Function){.module = caller->module,
                       .package = caller->package,
                       .node = at->node,
                       .name = "drop",
                       .qualified = combine(arena, "drop[", owner.name, "]"),
                       .arity = 1,
                       .params = NEW(arena, Binding, 1),
                       .result = {.kind = UNIT, .name = "()"},
                       .mir = NEW(arena, Mir, 1)};
    *drop->mir = (Mir){0};
    *drop->params = (Binding){.type = reference_to(arena, MUT_PTR, owner), .slot = 1};
    Builder b = {.arena = arena, .checked = checked, .function = drop, .mir = drop->mir};
    (void)temporary(&b, drop->result);
    const Operand ptr = temporary(&b, drop->params->type);
    place(&b, fresh(&b));
    if (may_destroy(owner)) {
        const Operand value = pointed_to(arena, ptr);
        BasicBlock *next = fresh(&b);
        emit(&b, (Instruction){.kind = DESTROY,
                               .left = {.type = owner},
                               .field = value.field,
                               .dest = value.slot,
                               .target = next,
                               .at = at});
        place(&b, next);
    }
    emit(&b, (Instruction){.kind = RET});
    enqueue(checked, drop);
    return drop;
}
