#include "check.h"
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
    const Type element = *element_of(sequence);
    if (!may_destroy(element) || (sequence.kind == ARRAY_TYPE && !array_length(sequence))) {
        return next;
    }
    Operand limit = sequence.kind == ARRAY_TYPE ? count(array_length(sequence))
                                                : temporary(b, primitive("usize"));
    const Operand index = temporary(b, primitive("usize"));
    const Operand more = temporary(b, primitive("bool"));
    BasicBlock *test = fresh(b), *advance = fresh(b);
    place(b, test);
    emit(b, (Instruction){.kind = CALCULATE,
                          .op = V_LT,
                          .dest = more.slot,
                          .args = (Operand[2]){index, limit},
                          .at = b->scope});
    Instruction *branch =
        emit(b, (Instruction){.kind = SWITCH,
                              .args = (Operand[1]){more},
                              .data.branch = &(Branch){.other = next, .value = 1}});
    place(b, advance);
    emit(b, (Instruction){.kind = CALCULATE,
                          .op = V_ADD,
                          .dest = index.slot,
                          .args = (Operand[2]){index, count(1)},
                          .at = b->scope});
    jump(b, test);
    Projection *at = NEW(b->arena, Projection, 1);
    *at = (Projection){
        .kind = INDEX_PATH, .container = sequence, .start = index.slot, .parent = values.field};
    branch->target =
        end_value(b, (Operand){.type = element, .slot = values.slot, .field = at}, advance);
    BasicBlock *first = fresh(b);
    place(b, first);
    emit(b, (Instruction){.kind = COPY, .dest = index.slot, .args = (Operand[1]){count(0)}});
    jump(b, test);
    if (sequence.kind == SLICE_TYPE) {
        BasicBlock *read = fresh(b);
        place(b, read);
        emit(b, (Instruction){.kind = LENGTH, .dest = limit.slot, .args = (Operand[1]){values}});
        jump(b, first);
        first = read;
    }
    return first;
}
static BasicBlock *end_fields(Builder *b, Operand value, size_t start, size_t length,
                              BasicBlock *next) {
    const Member *fields = record_of(value.type)->members;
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
    const Record *r = record_of(value.type);
    Instruction end = {.kind = SWITCH, .data.branch = &(Branch){.other = next}};
    SwitchCase **tail = &end.data.branch->more;
    for (size_t j = 0; j < r->variant_count; ++j) {
        const Variant *v = &r->variants[j];
        BasicBlock *then = end_fields(b, value, v->start, v->count, next);
        if (then == next) {
            continue;
        }
        if (!end.target) {
            end.target = then;
            end.data.branch->value = v->index;
        } else {
            *tail = NEW(b->arena, SwitchCase, 1);
            **tail = (SwitchCase){.value = v->index, .target = then};
            tail = &(*tail)->next;
        }
    }
    if (!end.target) {
        return next;
    }
    BasicBlock *first = fresh(b);
    place(b, first);
    Operand tag = temporary(b, tag_type(r));
    end.args = &tag;
    emit(b,
         (Instruction){
             .kind = DISCRIMINANT, .args = (Operand[1]){value}, .dest = tag.slot, .at = b->scope});
    emit(b, end);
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
        // Its table then has no place for what ends the value.
        if (!b->checked->drop_in_place) {
            return next;
        }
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
                              .args = arg,
                              .dest = dest.slot,
                              .target = next,
                              .at = b->scope,
                              .data.call = &(Invocation){
                                  .callee = method, .method_slot = TABLE_DROP, .arity = 1}});
        return first;
    }
    const Record *record = record_if_any(type);
    // One whose fields are wrong may hold itself, and one that does has no end.
    if (!record || record->incomplete || record->recursive) {
        return next;
    }
    next = type.kind == ENUM_TYPE ? end_variant(b, value, next)
                                  : end_fields(b, value, 0, record_of(type)->count, next);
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
    emit(b, (Instruction){
                .kind = ADDRESS, .args = (Operand[1]){value}, .at = borrow, .dest = arg->slot});
    const Operand dest = temporary(b, method->result);
    emit(b, (Instruction){.kind = INVOKE,
                          .args = arg,
                          .at = borrow,
                          .dest = dest.slot,
                          .target = next,
                          .data.call = &(Invocation){.callee = method, .arity = 1}});
    return first;
}
void expand_destructors(Checked *checked, Function *f) {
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
        if (i->kind == DESTROY && checked->lang.items[LI_DESTROY] && may_destroy(i->args[0].type)) {
            const Operand value = {.type = i->args[0].type, .field = i->field, .slot = i->dest};
            BasicBlock *first = end_value(&b, value, i->target);
            *i = (Instruction){.kind = GOTO, .target = first};
        }
        if (block == last) {
            break;
        }
    }
}
void drop_method(Checked *checked, Function *drop) {
    Arena *arena = checked->program->arena;
    drop->mir = NEW(arena, Mir, 1);
    *drop->mir = (Mir){0};
    Builder b = {.arena = arena, .checked = checked, .function = drop, .mir = drop->mir};
    (void)temporary(&b, drop->result);
    const Operand ptr = temporary(&b, drop->params->type);
    place(&b, fresh(&b));
    const Operand value = pointed_to(arena, ptr);
    BasicBlock *next = fresh(&b);
    emit(&b, (Instruction){.kind = DESTROY,
                           .args = (Operand[1]){{.type = value.type}},
                           .field = value.field,
                           .dest = value.slot,
                           .target = next});
    place(&b, next);
    emit(&b, (Instruction){.kind = RET});
    finish_body(checked, drop);
}
