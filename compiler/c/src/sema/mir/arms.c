#include "arms.h"
#include "base/arena.h"
#include "builder.h"
#include "conditions.h"
#include "lower.h"
#include "mir.h"
#include "operands.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "sema/types/variance.h"
#include "syntax/node.h"
#include <assert.h>
#include <string.h>

typedef struct Name Name;
struct Name {
    Binding *binding;
    const Local *storage;
    Name *next;
};
typedef struct {
    Operand value, loan;
    const Expr *source;
} Subject;
typedef struct {
    Subject *items;
    size_t count;
} Subjects;
typedef enum { TENTATIVE, FINAL } Phase;

static Operand subject(Lowering *l, const Expr *expr) {
    assert(expr);
    if (expr->kind == GLOBAL && copyable(expr->type)) {
        return operand(l, expr);
    }
    switch (expr->kind) {
    case TAKE:
        return operand(l, expr);
    case DEREF:
    case BINDING:
    case PROJECT:
    case INDEX:
    case SLICE: {
        Operand place_value = operand(l, expr);
        place_value.moving = false;
        return place_value;
    }
    default: {
        Operand temp = in_temp(l, expr);
        temp.moving = true;
        return temp;
    }
    }
}

static Operand part(Lowering *l, Operand value, const Expr *p, size_t index) {
    if (p->type.kind == NEVER) {
        stop_after_never(l);
        return value;
    }
    const Member *member = &record_of(value.type)->members[field_start(p) + index];
    Operand field = project(l->b.storage, value, member);
    field.moving = value.moving;
    return field;
}
static void lend(Lowering *l, Operand source, size_t dest, const Expr *site, Type type) {
    source.moving = false;
    emit(&l->b, (Instruction){.kind = ADDRESS,
                              .at = site,
                              .type = type,
                              .dest = dest,
                              .args = (Operand[1]){source},
                              .data.address.of = site});
}
static Operand matches_text(Lowering *l, Operand value, const Expr *p) {
    Operand *args = NEW(l->b.storage, Operand, 2);
    const Type ref = reference_to(l->b.checked->program->arena, SHARED_REF, p->type);
    args[0] = temporary(&l->b, ref);
    lend(l, value, args[0].slot, p, ref);
    Expr *text = NEW(l->b.storage, Expr, 1);
    *text = *p;
    text->type = ref;
    args[1] = operand(l, text);
    const Type boolean = primitive("bool");
    Operand result = temporary(&l->b, boolean);
    BasicBlock *next = fresh(&l->b);
    emit(&l->b, (Instruction){.kind = INVOKE,
                              .dest = result.slot,
                              .args = args,
                              .target = next,
                              .at = p,
                              .arg_count = 2,
                              .data.call.callee = l->b.checked->text_eq});
    place(&l->b, next);
    return result;
}
static void test(Lowering *l, Operand value, const Shape *shape, BasicBlock *fail) {
    const Expr *p = shape->pattern;
    value.moving = false;
    if (p->kind == DEREF) {
        test(l, pointed_to(l->b.storage, value), shape->fields, fail);
        return;
    }
    if (p->kind == VARIANT || p->kind == LITERAL) {
        Operand key = value;
        uint64_t bits = 0;
        if (p->kind == VARIANT) {
            const Type tag = tag_type(record_if_any(value.type));
            key = temporary(&l->b, tag);
            emit(&l->b,
                 (Instruction){
                     .kind = DISCRIMINANT, .args = (Operand[1]){value}, .dest = key.slot, .at = p});
            bits = p->value.variant->index;
        } else if (p->type.kind == STR_TYPE) {
            key = matches_text(l, value, p);
            bits = 1;
        } else if (p->type.kind == FLOAT) {
            const Type boolean = primitive("bool");
            key = temporary(&l->b, boolean);
            emit(&l->b, (Instruction){.kind = CALCULATE,
                                      .data.op = V_EQ,
                                      .args = (Operand[2]){value, operand(l, p)},
                                      .dest = key.slot,
                                      .at = p});
            bits = 1;
        } else {
            bits = p->value.bits;
        }
        BasicBlock *next = fresh(&l->b);
        branch(&l->b, key, bits, next, fail);
        place(&l->b, next);
    }
    if (shape->fields) {
        for (size_t i = 0; i < field_count(p); i++) {
            test(l, part(l, value, p, i), &shape->fields[i], fail);
        }
    }
}
// Whether evaluating the expression runs nothing: it is a value that has a name, or a part of one.
static bool is_path(const Expr *e) {
    while (e->kind == PROJECT || e->kind == DEREF || e->kind == TAKE) {
        e = e->first;
    }
    return e->kind == LITERAL || e->kind == PARAM_VALUE || e->kind == BINDING || e->kind == GLOBAL;
}
static void protect(Lowering *l, Subject *s) {
    const Type ty = reference_to(l->b.checked->program->arena, SHARED_REF, s->value.type);
    s->loan = temporary(&l->b, ty);
    Operand held = s->value;
    held.moving = false;
    emit(&l->b, (Instruction){.kind = ADDRESS,
                              .at = s->source,
                              .type = ty,
                              .dest = s->loan.slot,
                              .args = (Operand[1]){held},
                              .data.address = {.of = s->source, .is_matched = true}});
}
static void release(Lowering *l, Subjects subjects) {
    for (size_t j = 0; j < subjects.count; ++j) {
        Operand loan = subjects.items[j].loan;
        if (loan.type.kind != UNKNOWN) {
            const size_t slot = temporary(&l->b, loan.type).slot;
            emit(&l->b, (Instruction){.kind = COPY, .args = (Operand[1]){loan}, .dest = slot});
        }
    }
}
static Name **allocate_names(Lowering *l, Name **tail, const Shape *shapes, size_t count) {
    for (size_t i = 0; i < count; i++) {
        const Expr *p = shapes[i].pattern;
        if (p->kind == BOUND) {
            Binding *binding = p->value.binding;
            binding->slot = add_local(l->b.storage, l->b.mir, binding->type, binding->name);
            *tail = NEW(l->b.storage, Name, 1);
            **tail = (Name){.binding = binding, .storage = l->b.mir->last};
            tail = &(*tail)->next;
        } else if (shapes[i].fields) {
            tail = allocate_names(l, tail, shapes[i].fields, p->kind == DEREF ? 1 : field_count(p));
        }
    }
    return tail;
}
static void bind_fields(Lowering *l, Operand value, const Shape *shape, Phase phase) {
    const Expr *p = shape->pattern;
    if (p->kind == BOUND) {
        const Binding *name = p->value.binding;
        const bool by_ref = binds_loan(p);
        if (phase == TENTATIVE) {
            if (!name->guard_slot && !by_ref) {
                value = pointed_to(l->b.storage, value);
            }
            const Type ty = reference_to(l->b.checked->program->arena, SHARED_REF, value.type);
            lend(l, value, name->guard_slot ? name->guard_slot : name->slot, p, ty);
        } else if (by_ref) {
            lend(l, value, name->slot, p, name->type);
        } else {
            emit(&l->b,
                 (Instruction){
                     .kind = COPY, .args = (Operand[1]){value}, .dest = name->slot, .at = p});
        }
    } else if (p->kind == DEREF) {
        if (value.moving && phase == FINAL) {
            const size_t held = temporary(&l->b, value.type).slot;
            emit(&l->b,
                 (Instruction){.kind = COPY, .args = (Operand[1]){value}, .dest = held, .at = p});
            value = (Operand){.slot = held, .type = value.type};
        }
        bind_fields(l, pointed_to(l->b.storage, value), shape->fields, phase);
    } else if (shape->fields) {
        for (size_t i = 0; i < field_count(p); i++) {
            bind_fields(l, part(l, value, p, i), &shape->fields[i], phase);
        }
    }
}
static void end_taken(Lowering *l, Operand value, const Shape *shape, bool root) {
    const Expr *p = shape->pattern;
    if (p->kind == BOUND || p->kind == DEREF) {
        return;
    }
    if (p->kind == WILD && needs_drop(value.type)) {
        destroy(l, value, p);
        return;
    }
    if (p->kind == VARIANT || p->kind == TUPLE || p->kind == STRUCT) {
        const size_t count = field_count(p);
        for (size_t i = 0; i < count; i++) {
            end_taken(l, part(l, value, p, i), &shape->fields[i], false);
        }
    } else if (!root) {
        return;
    }
    l->b.mir->has_moves = true;
    emit(&l->b,
         (Instruction){
             .kind = DEINIT, .dest = value.slot, .field = value.field, .at = value.source.use});
}
static void choose(Lowering *l, const Expr *arm, Subjects values, const Name *names, Phase phase,
                   BasicBlock *fail, BasicBlock *body) {
    for (size_t i = 0; i < arm->value.arm->count; ++i) {
        const bool last = i + 1 == arm->value.arm->count;
        const Shape *row = arm->value.arm->rows[i];
        BasicBlock *next = last ? fail : fresh(&l->b);
        if (next) {
            for (size_t j = 0; j < values.count; j++) {
                test(l, values.items[j].value, &row[j], next);
            }
        }
        if (phase == FINAL) {
            for (const Name *name = names; name; name = name->next) {
                emit(&l->b, (Instruction){.kind = LIVE, .dest = name->storage->slot});
            }
        }
        for (size_t j = 0; j < values.count; j++) {
            bind_fields(l, values.items[j].value, &row[j], phase);
            if (phase == FINAL && values.items[j].value.moving) {
                end_taken(l, values.items[j].value, &row[j], true);
            }
        }
        jump(&l->b, body);
        if (!last) {
            place(&l->b, next);
        }
    }
}
static void activate(Lowering *l, const Name *names, BasicBlock *body) {
    place(&l->b, body);
    for (const Name *p = names; p; p = p->next) {
        cleanup(l, p->storage, NULL);
    }
}

static bool total_fields(const Expr *pattern) {
    for (const Expr *field = pattern->first; field; field = field->next) {
        if (field->kind == WILD || field->kind == BOUND) {
            continue;
        }
        if ((field->kind != STRUCT && field->kind != TUPLE && field->kind != DEREF) ||
            !total_fields(field)) {
            return false;
        }
    }
    return true;
}
// Whether the pattern takes some variants and every value of each.
static bool names_whole(const Expr *p, bool *taken) {
    if (p->kind == ALTERNATIVE) {
        for (const Expr *side = p->first; side; side = side->next) {
            if (!names_whole(side, taken)) {
                return false;
            }
        }
        return true;
    }
    if (p->kind != VARIANT) {
        return false;
    }
    taken[p->value.variant->index] = true;
    return total_fields(p);
}
// An arm for each variant that an `is` of a must-close enum leaves out, as one that holds nothing
// to close may end. NULL where the test leaves some value of a variant that it names.
static const Expr *rest_of(Arena *arena, const Expr *test) {
    const Expr *p = test->first;
    if (!must_close(p->type) || p->type.kind != ENUM_TYPE) {
        return NULL;
    }
    const Record *r = record_of(p->type);
    bool *taken = NEW(arena, bool, r->variant_count);
    memset(taken, 0, r->variant_count * sizeof *taken);
    if (!names_whole(p, taken)) {
        return NULL;
    }
    Shape **rows = (Shape **)NEW(arena, Shape *, r->variant_count);
    uint32_t count = 0;
    for (size_t i = 0; i < r->variant_count; i++) {
        if (taken[i]) {
            continue;
        }
        const Variant *variant = &r->variants[i];
        Expr *fields = NULL, **tail = &fields;
        Shape *parts = NEW(arena, Shape, variant->count);
        for (size_t j = 0; j < variant->count; j++) {
            const Type type = r->members[variant->start + j].type;
            *tail = new_expr(arena, test->node, WILD, type, NULL);
            parts[j] = (Shape){.pattern = *tail};
            tail = &(*tail)->next;
        }
        Expr *side = new_expr(arena, test->node, VARIANT, p->type, fields);
        side->value.variant = variant;
        rows[count] = NEW(arena, Shape, 1);
        *rows[count] = (Shape){.pattern = side, .fields = parts};
        count++;
    }
    if (!count) {
        return NULL;
    }
    Expr *rest = new_expr(arena, test->node, ARM, unknown_type(), NULL);
    rest->value.arm->rows = rows;
    rest->value.arm->count = count;
    return rest;
}
// Goes to `body` where the first pattern of `test` matches, and else to `no`, once what it leaves
// of the value and the locals down to `outer` have ended.
static void choose_or_end(Lowering *l, const Expr *test, Subjects of, const Name *names,
                          BasicBlock *body, BasicBlock *no, Cleanup *outer) {
    BasicBlock *fail = fresh(&l->b);
    // The variant of a loop may be all that a value is.
    l->may_skip = l->may_skip || test->value.arm->looped;
    choose(l, test, of, names, FINAL, fail, body);
    place(&l->b, fail);
    Cleanup *temps = l->cleanup;
    const Operand value = of.items->value;
    if (value.moving) {
        const Expr *rest = rest_of(l->b.storage, test);
        BasicBlock *after = fresh(&l->b);
        if (rest) {
            choose(l, rest, of, NULL, FINAL, NULL, after);
        } else {
            if (needs_drop(value.type)) {
                destroy(l, value, must_close(value.type) ? test : NULL);
            } else {
                emit(&l->b, (Instruction){.kind = DEINIT,
                                          .dest = value.slot,
                                          .field = value.field,
                                          .at = value.source.use});
            }
            jump(&l->b, after);
        }
        place(&l->b, after);
    }
    unwind(l, outer, test);
    jump(&l->b, no);
    l->cleanup = temps;
}
void lower_is(Lowering *l, const Expr *expr, BasicBlock *no, Cleanup *outer) {
    const Expr *source = expr->first->next;
    Subject s = {.value = subject(l, source), .source = source};
    Name *names = NULL;
    allocate_names(l, &names, expr->value.arm->rows[0], 1);
    BasicBlock *body = fresh(&l->b);
    choose_or_end(l, expr, (Subjects){.items = &s, .count = 1}, names, body, no, outer);
    activate(l, names, body);
}
void unpack(Lowering *l, const Expr *stmt) {
    const Expr *source = stmt->first->next, *otherwise = source->next;
    Cleanup *mark = l->cleanup;
    Subject s = {.value = subject(l, source), .source = source};
    const Subjects of = {.items = &s, .count = 1};
    BasicBlock *body = fresh(&l->b);
    if (!otherwise) {
        choose(l, stmt, of, NULL, FINAL, NULL, body);
        place(&l->b, body);
        return;
    }
    BasicBlock *no = fresh(&l->b);
    choose_or_end(l, stmt, of, NULL, body, no, mark);
    place(&l->b, body);
    unwind(l, mark, stmt);
    BasicBlock *join = fresh(&l->b);
    jump(&l->b, join);
    place(&l->b, no);
    into(l, otherwise, SIZE_MAX);
    unwind(l, mark, stmt);
    jump(&l->b, join);
    place(&l->b, join);
}
static bool lends_binding(const Shape *row, size_t count, const Binding *name) {
    for (size_t j = 0; j < count; j++) {
        const Expr *p = row[j].pattern;
        if (p->kind == BOUND && p->value.binding == name && binds_loan(p)) {
            return true;
        }
        if (row[j].fields &&
            lends_binding(row[j].fields, p->kind == DEREF ? 1 : field_count(p), name)) {
            return true;
        }
    }
    return false;
}
static bool lent_in_arm(const Expr *arm, size_t count, const Binding *name) {
    for (size_t i = 0; i < arm->value.arm->count; i++) {
        if (lends_binding(arm->value.arm->rows[i], count, name)) {
            return true;
        }
    }
    return false;
}
static void guarded(Lowering *l, const Expr *arm, Subjects values, const Name *names,
                    BasicBlock *next, BasicBlock *body) {
    const Expr *guard = arm->value.arm->guard;
    BasicBlock *look = fresh(&l->b), *fail = fresh(&l->b);
    for (const Name *n = names; n; n = n->next) {
        if (lent_in_arm(arm, values.count, n->binding)) {
            n->binding->slot = temporary(&l->b, n->binding->type).slot;
        } else {
            const Type type =
                reference_to(l->b.checked->program->arena, SHARED_REF, n->binding->type);
            n->binding->guard_slot = temporary(&l->b, type).slot;
        }
    }
    choose(l, arm, values, names, TENTATIVE, next, look);
    place(&l->b, look);
    for (size_t j = 0; j < values.count; ++j) {
        if (!values.items[j].value.moving) {
            protect(l, &values.items[j]);
        }
    }
    conditional(l, guard, fail, l->cleanup);
    for (const Name *n = names; n; n = n->next) {
        n->binding->slot = n->storage->slot;
        n->binding->guard_slot = 0;
    }
    release(l, values);
    choose(l, arm, values, names, FINAL, NULL, body);
    place(&l->b, fail);
    release(l, values);
    jump(&l->b, next);
}

void lower_match(Lowering *l, const Expr *expr, size_t dest) {
    const size_t count = expr->value.arity;
    const Expr *values = expr->first;
    // The arms with no guard cover every value, so the last of them matches untested, and none
    // after it is reached.
    const Expr *last = NULL;
    bool has_guard = false;
    while (values && values->kind == ARM) {
        if (values->value.arm->guard) {
            has_guard = true;
        } else {
            last = values;
        }
        values = values->next;
    }
    Subjects sources = {.items = NEW(l->b.storage, Subject, count), .count = count};
    const Expr *source = values;
    for (size_t i = 0; i < count; i++, source = source->next) {
        Subject *item = &sources.items[i];
        assert(source);
        *item = (Subject){.source = source};
        // Any pattern is taken as one that matches, so nothing reaches a later arm.
        l->may_skip = l->may_skip || without_reference(source->type).kind == NEVER;
        if (source->kind == TAKE && (has_guard || count > 1)) {
            // What leads to it is made before its own local, so it ends after it.
            const Operand taken = operand(l, source);
            const size_t slot = local(l, source->type, NULL);
            emit(&l->b, (Instruction){
                            .kind = COPY, .dest = slot, .args = (Operand[1]){taken}, .at = source});
            item->value = (Operand){.type = source->type, .slot = slot, .moving = true};
        } else {
            item->value = subject(l, source);
        }
        if (!item->value.moving) {
            for (const Expr *later = source->next; later; later = later->next) {
                if (!is_path(later)) {
                    protect(l, item);
                    break;
                }
            }
        }
    }
    release(l, sources);
    BasicBlock *join = fresh(&l->b);
    Cleanup *mark = l->cleanup;
    for (const Expr *arm = expr->first; arm != values; arm = arm->next) {
        const Expr *value = arm->first;
        for (size_t i = 0; i < count; ++i) {
            value = value->next;
        }
        BasicBlock *next = arm == last ? NULL : fresh(&l->b), *body = fresh(&l->b);
        // Nothing may be left for an arm after a loop's.
        l->may_skip = l->may_skip || arm->value.arm->looped;
        Name *names = NULL;
        allocate_names(l, &names, arm->value.arm->rows[0], count);
        if (arm->value.arm->guard) {
            guarded(l, arm, sources, names, next, body);
            value = value->next;
        } else {
            choose(l, arm, sources, names, FINAL, next, body);
        }
        activate(l, names, body);
        Cleanup *bound = l->cleanup;
        into(l, value, dest);
        unwind(l, bound, value);
        unwind(l, mark, arm);
        jump(&l->b, join);
        if (!next) {
            break;
        }
        place(&l->b, next);
    }
    if (!last) {
        // Of guarded arms alone, a value of `Never` is what comes here.
        jump(&l->b, join);
    }
    place(&l->b, join);
}
