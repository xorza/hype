#include "destructor.h"
#include "base/arena.h"
#include "lower.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/on_demand.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/variance.h"
#include "syntax/node.h"
#include <assert.h>

// The most parts, itself among them, that the end of a part is written out for in place. One of
// more ends by a call of its type's own `drop_in_place`, so what is written does not double with
// each type that holds two of another.
#define INLINE_PARTS_MAX 8U

static BasicBlock *end_value(Builder *b, Operand value, BasicBlock *next);

static Operand temporary(Builder *b, Type type) {
    const size_t slot = add_local(b->storage, b->mir, type, NULL);
    return (Operand){.type = type, .slot = slot};
}
static Operand count(size_t value) {
    return (Operand){.type = primitive("usize"), .slot = SIZE_MAX, .value = value};
}
// Calls `callee`, which gives `()`, with `value` lent as its `parameter`, a `&mut` or a pointer.
static BasicBlock *call_with_address(Builder *b, Function *callee, Type parameter, Operand value,
                                     BasicBlock *next) {
    BasicBlock *first = fresh(b);
    place(b, first);
    Operand *arg = NEW(b->storage, Operand, 1);
    const Type reference = reference_to(b->storage, MUT_REF, value.type);
    *arg = temporary(b, reference);
    arg->moving = true;
    const Expr *borrow = new_expr(b->storage, b->body->node, BORROW, reference, NULL);
    emit(b, (Instruction){
                .kind = ADDRESS, .args = (Operand[1]){value}, .at = borrow, .dest = arg->slot});
    if (parameter.kind == MUT_PTR) {
        Operand *lent = arg;
        arg = NEW(b->storage, Operand, 1);
        *arg = temporary(b, parameter);
        const Expr *at = new_expr(b->storage, b->body->node, TO_POINTER, parameter, NULL);
        emit(b, (Instruction){.kind = CAST, .args = lent, .at = at, .dest = arg->slot});
    }
    const Operand dest = temporary(b, callee->result);
    emit(b, (Instruction){.kind = INVOKE,
                          .args = arg,
                          .at = borrow,
                          .dest = dest.slot,
                          .target = next,
                          .data.call = &(Invocation){.callee = callee, .arity = 1}});
    return first;
}
// Takes the parts that the end of a value of the type is written for, itself among them, from
// `left`. Whether there were as many.
static bool take_parts(Type type, size_t *left) {
    if (!*left) {
        return false;
    }
    --*left;
    if (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE) {
        return take_parts(*element_of(type), left);
    }
    const Record *record =
        type.kind == DYN_TYPE || type.kind == FUNCTION_TYPE ? NULL : whole_record(type);
    if (!record || record->incomplete || record->recursive) {
        return true;
    }
    record = record_of(type);
    size_t count = record->count;
    if (type.kind == ENUM_TYPE) {
        count = 0;
        for (size_t j = 0; j < record->variant_count; ++j) {
            const Variant *v = &record->variants[j];
            count = v->start + v->count > count ? v->start + v->count : count;
        }
    }
    for (size_t j = 0; j < count; ++j) {
        const Type part = record->members[j].type;
        if (may_destroy(part) && !take_parts(part, left)) {
            return false;
        }
    }
    return true;
}
static BasicBlock *end_part(Builder *b, Operand value, BasicBlock *next) {
    Function *drop = b->checked->drop_in_place;
    size_t left = INLINE_PARTS_MAX;
    if (!drop || take_parts(value.type, &left)) {
        return end_value(b, value, next);
    }
    Arena *arena = b->checked->program->arena;
    const Generics g = fresh_arguments(arena, drop->generics);
    g.args[0].type = value.type;
    return call_with_address(b, function_instance(arena, drop, g),
                             reference_to(b->storage, MUT_PTR, value.type), value, next);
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
                          .data.op = V_LT,
                          .dest = more.slot,
                          .args = (Operand[2]){index, limit},
                          .at = b->body});
    Instruction *branch =
        emit(b, (Instruction){.kind = SWITCH,
                              .args = (Operand[1]){more},
                              .data.branch = &(Branch){.other = next, .value = 1}});
    place(b, advance);
    emit(b, (Instruction){.kind = CALCULATE,
                          .data.op = V_ADD,
                          .dest = index.slot,
                          .args = (Operand[2]){index, count(1)},
                          .at = b->body});
    jump(b, test);
    Projection *at = NEW(b->storage, Projection, 1);
    *at = (Projection){
        .kind = INDEX_PATH, .container = sequence, .start = index.slot, .parent = values.field};
    branch->target =
        end_part(b, (Operand){.type = element, .slot = values.slot, .field = at}, advance);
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
            Operand part = project(b->storage, value, field);
            part.moving = false;
            next = end_part(b, part, next);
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
            *tail = NEW(b->storage, SwitchCase, 1);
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
             .kind = DISCRIMINANT, .args = (Operand[1]){value}, .dest = tag.slot, .at = b->body});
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
    Arena *arena = b->checked->program->arena;
    Argument arg = {.type = type};
    const Bound goal = {.trait = trait,
                        .args = {.params = trait->generics.params, .args = &arg, .count = 1}};
    const Selection found = select_impl(arena, &goal);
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
    return function_instance(arena, method, found.args);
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
        Operand *arg = NEW(b->storage, Operand, 1);
        if (value.field && value.field->kind == DEREF_PATH) {
            value.field = value.field->parent;
            value.type = reference_to(b->storage, MUT_PTR, value.type);
        }
        *arg = value;
        Function *method = b->checked->lang.items[LI_DESTROY]->value.trait->methods;
        signature(b->checked, method);
        const Operand dest = temporary(b, method->result);
        emit(b, (Instruction){.kind = INVOKE,
                              .args = arg,
                              .dest = dest.slot,
                              .target = next,
                              .at = b->body,
                              .data.call = &(Invocation){
                                  .callee = method, .method_slot = TABLE_DROP, .arity = 1}});
        return first;
    }
    const Record *record = whole_record(type);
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
    return call_with_address(b, method, method->params[0].type, value, next);
}
void expand_destructors(Checked *checked, Function *f) {
    Mir *mir = f->mir;
    Builder b = {.storage = checked->program->arena, .checked = checked, .function = f, .mir = mir};
    b.body = f->body;
    if (!b.body) {
        b.body = new_expr(b.storage, f->node, BLOCK, f->result, NULL);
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
    Builder b = {.storage = arena, .checked = checked, .function = drop, .mir = drop->mir};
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
