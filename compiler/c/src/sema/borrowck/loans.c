#include "loans.h"
#include "access.h"
#include "base/arena.h"
#include "kept_pointers.h"
#include "liveness.h"
#include "loan_call.h"
#include "loan_signature.h"
#include "loan_withs.h"
#include "same_regions.h"
#include "search.h"
#include "sema/hir/hir.h"
#include "sema/mir/constants.h"
#include "sema/mir/mir.h"
#include "sema/mir/paths.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/regions.h"
#include "sema/types/type.h"
#include "syntax/node.h"
#include <assert.h>

Lifetime *new_lifetimes(Loans *loans, size_t count) {
    Lifetime *values = NEW(loans->scratch, Lifetime, count);
    for (size_t i = 0; i < count; ++i) {
        values[i] = (Lifetime){.id = loans->region_count++, .slot = SIZE_MAX, .position = i};
    }
    return values;
}

static void append_constraint(Loans *loans, Lifetime *longer, Lifetime *shorter,
                              const Instruction *at) {
    Constraint *edge = NEW(loans->scratch, Constraint, 1);
    *edge = (Constraint){.shorter = shorter, .at = at};
    if (longer->last) {
        longer->last->next = edge;
    } else {
        longer->first = edge;
    }
    longer->last = edge;
}

void add_constraint(Loans *loans, Lifetime *longer, Lifetime *shorter, const Instruction *at) {
    if (longer == shorter || longer == &loans->constant || !longer || !shorter) {
        return;
    }
    if (at) {
        append_constraint(loans, longer, shorter, at);
        return;
    }
    Constraint *promise = NEW(loans->scratch, Constraint, 1);
    *promise = (Constraint){.shorter = shorter, .next = longer->guarantees};
    longer->guarantees = promise;
}

void relate(Loans *loans, Lifetime *from, Lifetime *into, bool invariant, const Instruction *at) {
    add_constraint(loans, from, into, at);
    if (invariant) {
        add_constraint(loans, into, from, at);
    }
}

// The regions of what holds the place that the last step of `field` leads to, by one of the place.
static SourceRegion outward(const Loans *loans, const Projection *field, size_t position) {
    if (field->kind == FIELD_PATH) {
        return field_regions(loans->scratch, field->container, field->step.member, position);
    }
    const bool lent = field->kind == DEREF_PATH && !pointer(field->container);
    return (SourceRegion){.position = position + (lent ? 1U : 0U)};
}

Lifetime *place_lifetime(Loans *loans, size_t slot, const Projection *field, size_t position,
                         const Instruction *at) {
    for (; field && slot != SIZE_MAX && position != SIZE_MAX; field = field->parent) {
        const SourceRegion of = outward(loans, field, position);
        position = of.position;
        if (of.next) {
            Lifetime *first = place_lifetime(loans, slot, field->parent, position, at);
            for (const SourceRegion *p = of.next; p; p = p->next) {
                Lifetime *other = place_lifetime(loans, slot, field->parent, p->position, at);
                relate(loans, first, other, true, at);
            }
            return first;
        }
    }
    if (slot == SIZE_MAX) {
        return NULL;
    }
    if (position == SIZE_MAX) {
        return &loans->constant;
    }
    const LocalInfo *owner = &loans->locals[slot];
    assert(position < owner->count);
    return &owner->regions[position];
}
Lifetime *argument_lifetime(Loans *loans, Operand arg, size_t position, const Instruction *at) {
    return place_lifetime(loans, arg.slot, arg.field, position, at);
}

const Lifetime *place_region(const Loans *loans, size_t slot, const Projection *field,
                             size_t position) {
    if (slot == SIZE_MAX) {
        return NULL;
    }
    for (; field && position != SIZE_MAX; field = field->parent) {
        position = outward(loans, field, position).position;
    }
    if (position == SIZE_MAX) {
        return &loans->constant;
    }
    assert(position < loans->locals[slot].count);
    return &loans->locals[slot].regions[position];
}
const Lifetime *argument_region(const Loans *loans, Operand arg, size_t position) {
    return place_region(loans, arg.slot, arg.field, position);
}

static Lifetime *dest(Loans *loans, const Instruction *i, size_t position) {
    return place_lifetime(loans, i->dest, i->field, position, i);
}

static void borrow_place(Loans *loans, Point *point) {
    const Instruction *i = point->instruction;
    const Operand arg = i->args[0];
    if (arg.slot == SIZE_MAX) {
        return;
    }
    // What is behind a pointer is lent by nothing, and a match holds the pointer.
    const Projection *field = arg.field;
    for (const Projection *p = arg.field; p; p = p->parent) {
        if (p->kind == DEREF_PATH && pointer(p->container)) {
            if (!i->data.address.is_matched) {
                return;
            }
            field = p->parent;
        }
    }
    Loan *loan = NEW(loans->scratch, Loan, 1);
    *loan = (Loan){
        .lifetime = {.id = loans->region_count++, .slot = SIZE_MAX}, .made = point, .field = field};
    *loans->tail = loan;
    loans->tail = &loan->next;
    if (i->kind == ADDRESS && i->data.address.is_reserved) {
        loans->locals[i->dest].reserved = i;
    }
    add_constraint(loans, &loan->lifetime, dest(loans, i, 0), i);
    const size_t count = region_count(arg.type);
    for (size_t j = 0; j < count; ++j) {
        add_constraint(loans, argument_lifetime(loans, arg, j, i), &loan->lifetime, i);
    }
    for (const Projection *p = field; p; p = p->parent) {
        if (p->kind == DEREF_PATH) {
            Lifetime *through = place_lifetime(loans, arg.slot, p->parent, 0, i);
            add_constraint(loans, through, &loan->lifetime, i);
            if (p->container.kind == SHARED_REF) {
                break;
            }
        }
    }
}

const Function *function_inside(Type type) {
    if (reference(type) || pointer(type)) {
        type = *element_of(type);
    } else if (record_if_any(type) && named_record(type)->generics.count) {
        type = named_record(type)->generics.args[0].type;
    }
    return type.kind == FUNCTION_TYPE ? signature_of(type) : NULL;
}

static void flow_value(Loans *loans, const Instruction *i, Operand arg) {
    const size_t count = region_count(arg.type);
    const bool borrowed = i->kind == ADDRESS || i->kind == MAKE_SLICE;
    const bool mutable_borrow = borrowed && i->type.kind == MUT_REF;
    const size_t offset = borrowed ? 1U : 0U;
    for (size_t j = 0; j < count; ++j) {
        const bool invariant = mutable_borrow || region_info(arg.type, j).invariant;
        relate(loans, argument_lifetime(loans, arg, j, i), dest(loans, i, offset + j), invariant,
               i);
    }
}

static void narrowed(Loans *loans, const Instruction *i, Type type) {
    const Function *from = function_inside(i->args[0].type);
    const Function *to = function_inside(type);
    assert(from);
    assert(to);
    const size_t offset = given_start(type);
    const size_t count = region_count(type);
    size_t next = 0;
    for (size_t j = 0; j < count; ++j) {
        Lifetime *into = dest(loans, i, j);
        if (j >= offset && j - offset < to->given_count &&
            !given_region(from, to->given[j - offset])) {
            if (offset > 1) {
                add_constraint(loans, into, dest(loans, i, 0), i);
            }
            continue;
        }
        const bool invariant = region_info(i->args[0].type, next).invariant;
        relate(loans, argument_lifetime(loans, i->args[0], next, i), into, invariant, i);
        ++next;
    }
    assert(next == region_count(i->args[0].type));
}

static void tell_same(const Loans *loans, const SameRegions *same, const Instruction *at) {
    if (same->narrow) {
        tell_narrow(loans->syntax, span_of(at->at->node), same->narrow, NULL);
    }
}
const SameRegions *kept_same(Loans *loans, const SameRegions **kept, Generics arguments,
                             const Instruction *at) {
    if (!*kept) {
        SameRegions *same = NEW(loans->arena, SameRegions, 1);
        *same = same_regions(loans->arena, loans->scratch, arguments);
        *kept = same;
    }
    tell_same(loans, *kept, at);
    return *kept;
}

static Lifetime *made_region(Loans *loans, const Instruction *i, ArgumentRegion r) {
    return dest(loans, i, part_start(i->type, r.argument) + r.position);
}
// A closure has the parameters of the function it is written in, which are held to their bounds
// there.
static void join_made(Loans *loans, const Instruction *i) {
    const Type type = i->type;
    if ((type.kind != STRUCT_TYPE && type.kind != ENUM_TYPE) || is_closure(type)) {
        return;
    }
    Record *r = type.data.record;
    const SameRegions *same = kept_same(loans, &r->same, r->generics, i);
    for (const RegionJoin *join = same->joins; join; join = join->next) {
        Lifetime *left = join->constant ? &loans->constant : made_region(loans, i, join->left);
        relate(loans, left, made_region(loans, i, join->right), true, i);
    }
}

static Lifetime *erased_region(Loans *loans, const Instruction *i, ArgumentRegion r) {
    if (!r.argument) {
        const Operand from = i->args[0];
        return argument_lifetime(loans, from, part_start(from.type, 0) + r.position, i);
    }
    const size_t object = part_start(i->type, 0);
    const size_t start = part_start(*element_of(i->type), r.argument - 1);
    return dest(loans, i, object + start + r.position);
}
static void join_erased(Loans *loans, const Instruction *i) {
    const SameRegions same = regions_erased(loans->arena, loans->scratch, i->args[0].type, i->type);
    tell_same(loans, &same, i);
    for (const RegionJoin *join = same.joins; join; join = join->next) {
        Lifetime *left = join->constant ? &loans->constant : erased_region(loans, i, join->left);
        relate(loans, left, erased_region(loans, i, join->right), true, i);
    }
}

static void field_values(Loans *loans, const Instruction *i) {
    const Type type = i->type;
    const size_t inputs = i->arg_count;
    for (size_t n = 0; n < inputs; ++n) {
        const Operand arg = i->args[n];
        if (arg.slot == SIZE_MAX) {
            continue;
        }
        const size_t regions = region_count(arg.type);
        for (size_t j = 0; j < regions; ++j) {
            const Projection part = {
                .kind = FIELD_PATH,
                .parent = i->field,
                .container = type,
                .step.member =
                    record_if_any(type) ? &record_of(type)->members[first_member(i) + n] : NULL};
            Lifetime *into = record_if_any(type) ? place_lifetime(loans, i->dest, &part, j, i)
                                                 : dest(loans, i, j);
            relate(loans, argument_lifetime(loans, arg, j, i), into,
                   region_info(arg.type, j).invariant, i);
        }
    }
}

static Lifetime *closure_region(Loans *loans, const Instruction *i, ClosureRegion region,
                                size_t captured, size_t given) {
    if (region.kind == CONSTANT_REGION) {
        return &loans->constant;
    }
    if (region.kind == PARAM_REGION) {
        return loans->params[region.position].region;
    }
    if (region.kind == CAPTURED_REGION) {
        return argument_lifetime(loans, i->args[0], captured + region.position, i);
    }
    const Function *fn = function_inside(i->type);
    size_t nth = 0;
    while (fn->given[nth] != region.position) {
        ++nth;
        assert(nth < fn->given_count);
    }
    return dest(loans, i, given + nth);
}
static const ClosureFacts no_facts = {0};
const ClosureFacts *closure_facts(const Function *closure) {
    if (closure->invalid) {
        return &no_facts;
    }
    assert(closure->facts);
    return closure->facts;
}
// Relates what the `fn` that `closure` is taken as gives at each call as the closure's body does.
static void tie_given(Loans *loans, const Instruction *i, const Function *closure, size_t captured,
                      size_t given) {
    for (const ClosureTie *tie = closure_facts(closure)->ties; tie; tie = tie->next) {
        add_constraint(loans, closure_region(loans, i, tie->longer, captured, given),
                       closure_region(loans, i, tie->shorter, captured, given), i);
    }
}

static void erase(Loans *loans, Point *point) {
    const Instruction *i = point->instruction;
    const Operand arg = i->args[0];
    const Expr *owned = i->data.erased.owned;
    if (owned && !promotable(owned)) {
        borrow_place(loans, point);
    }
    const Type type = i->type;
    const size_t count = region_count(type);
    const Function *fn = function_inside(type);
    const size_t given = given_start(type);
    size_t asked = given;
    if (fn) {
        const size_t results = region_count(fn->result);
        while (asked - given < fn->given_count && fn->given[asked - given] < results) {
            ++asked;
        }
    }
    for (size_t k = 0; k < loans->param_count; ++k) {
        const ParamRegion p = loans->params[k];
        if (holds_parameter(arg.type, p.parameter)) {
            for (size_t j = 0; j < asked; ++j) {
                add_constraint(loans, p.region, dest(loans, i, j), i);
            }
        }
    }
    const size_t regions = region_count(arg.type);
    const Type erased = element_if_any(arg.type) ? *element_of(arg.type) : arg.type;
    const bool closure = fn && is_closure(erased);
    if (closure) {
        tie_given(loans, i, named_record(erased)->closure, regions - region_count(erased), given);
    }
    for (size_t k = 0; k < regions; ++k) {
        Lifetime *from = argument_lifetime(loans, arg, k, i);
        const bool apart = closure || (reference(arg.type) && !k);
        const size_t end = apart && asked > given ? given : asked;
        for (size_t j = owned ? 1U : 0U; j < end; ++j) {
            add_constraint(loans, from, dest(loans, i, j), i);
        }
    }
    join_erased(loans, i);
    if (reference(arg.type)) {
        for (size_t j = 2; j < count; ++j) {
            add_constraint(loans, dest(loans, i, j), dest(loans, i, 0), i);
        }
    }
}

static void constrain(Loans *loans, Point *point) {
    const Instruction *i = point->instruction;
    if (i->kind == INVOKE) {
        constrain_call(loans, i);
        return;
    }
    if (i->kind < COPY || i->kind > INVOKE || i->dest == SIZE_MAX ||
        (!loans->locals[i->dest].count && !i->field && i->kind != ASSEMBLE)) {
        return;
    }
    if (i->kind == ASSEMBLE) {
        field_values(loans, i);
        join_made(loans, i);
        return;
    }
    // What both lend is the program's, which nothing outlives.
    if (i->kind == SHADER_REF || i->args[0].slot == SIZE_MAX) {
        return;
    }
    if (i->kind == ADDRESS) {
        borrow_place(loans, point);
        flow_value(loans, i, i->args[0]);
    } else if (i->kind == ERASE_TYPE) {
        erase(loans, point);
    } else if (i->kind == COPY && region_count(i->args[0].type) != region_count(i->type) &&
               function_inside(i->type)) {
        narrowed(loans, i, i->type);
    } else if (i->kind == CAST) {
        const Type to = i->type;
        if (pointer(to) && reference(i->args[0].type)) {
            const size_t count = region_count(to);
            for (size_t j = 0; j < count; ++j) {
                relate(loans, argument_lifetime(loans, i->args[0], j + 1, i), dest(loans, i, j),
                       region_info(to, j).invariant, i);
            }
        } else if (region_count(to) == region_count(i->args[0].type)) {
            flow_value(loans, i, i->args[0]);
        } else if (reference(to) && reference(i->args[0].type)) {
            add_constraint(loans, argument_lifetime(loans, i->args[0], 0, i), dest(loans, i, 0), i);
        }
    } else if (i->kind == COPY || i->kind == TO_SLICE || i->kind == MAKE_SLICE ||
               i->kind == UPCAST_TYPE || i->kind == REPEAT_VALUE || i->kind == OFFSET) {
        flow_value(loans, i, i->args[0]);
    }
}

static bool uses_references(const Mir *mir) {
    for (const Local *l = mir->locals; l; l = l->next) {
        if (holds_reference(l->type)) {
            return true;
        }
    }
    return false;
}
static void prepare(Loans *loans) {
    const Function *f = loans->function;
    const Mir *mir = f->mir;
    loans->locals = NEW(loans->scratch, LocalInfo, mir->count);
    for (const Local *l = mir->locals; l; l = l->next) {
        const size_t count = region_count(l->type);
        LocalInfo *info = &loans->locals[l->slot];
        *info = (LocalInfo){.local = l, .count = count};
        if (count) {
            info->regions = new_lifetimes(loans, count);
            for (size_t j = 0; j < count; ++j) {
                info->regions[j].slot = l->slot;
                const size_t outer = region_info(l->type, j).outer;
                // A body is held to it as well as promised it: one it calls may go by it.
                if (outer != SIZE_MAX) {
                    append_constraint(loans, &info->regions[j], &info->regions[outer], NULL);
                    add_constraint(loans, &info->regions[j], &info->regions[outer], NULL);
                }
            }
        }
    }
    const Function *root = f->enclosing ? f->enclosing : f;
    loans->params = NEW(loans->scratch, ParamRegion, root->generics.count);
    for (size_t k = 0; k < root->generics.count; ++k) {
        const Parameter *p = root->generics.params[k];
        if (!p->node || p->node->kind != N_TYPE_PARAM ||
            root->generics.args[k].type.kind != TYPE_PARAM) {
            continue;
        }
        loans->params[loans->param_count++] =
            (ParamRegion){.parameter = p, .region = new_lifetimes(loans, 1)};
    }
    for (size_t i = 0; i < mir->count; ++i) {
        const LocalInfo *info = &loans->locals[i];
        for (size_t j = 0; j < info->count; ++j) {
            for (size_t k = 0; k < loans->param_count; ++k) {
                if (outlived_by_parameter(info->local->type, j, loans->params[k].parameter)) {
                    append_constraint(loans, loans->params[k].region, &info->regions[j], NULL);
                    add_constraint(loans, loans->params[k].region, &info->regions[j], NULL);
                }
            }
        }
    }
}

void check_loans(const Flow *paths) {
    Function *f = paths->function;
    if (!f->body || (f->origin && !f->origin->reflecting)) {
        return;
    }
    if (!uses_references(f->mir)) {
        f->facts = &no_facts;
        return;
    }
    Loans loans = {.arena = paths->arena,
                   .scratch = paths->scratch,
                   .function = f,
                   .syntax = f->module->syntax,
                   .constant = {.slot = SIZE_MAX},
                   .region_count = 1};
    loans.tail = &loans.first;
    const size_t before = loans.syntax->problems.error_count;
    prepare(&loans);
    liveness(&loans, paths->drops);
    for (size_t j = 0; j < f->mir->block_count; ++j) {
        const Region *block = &loans.regions[j];
        for (size_t n = 0; n < block->count; ++n) {
            constrain(&loans, &block->points[n]);
        }
    }
    promise(&loans);
    Search found = new_search(&loans), known = new_search(&loans);
    const ClosureTie *ties = f->enclosing ? given_ties(&loans, &found) : NULL;
    check_signature(&loans, &found, &known);
    const ClosureUse *uses = check_withs(&loans, &found);
    check_access(&loans, &found);
    check_kept_pointers(&loans);
    if (loans.syntax->problems.error_count != before) {
        f->invalid = true;
    } else {
        Arena *arena = paths->arena;
        ClosureFacts *facts = NEW(arena, ClosureFacts, 1);
        *facts = (ClosureFacts){0};
        for (const ClosureUse *use = uses; use; use = use->next) {
            ClosureUse *kept = NEW(arena, ClosureUse, 1);
            *kept = *use;
            kept->next = facts->asks;
            facts->asks = kept;
        }
        for (const ClosureTie *tie = ties; tie; tie = tie->next) {
            ClosureTie *kept = NEW(arena, ClosureTie, 1);
            *kept = *tie;
            kept->next = facts->ties;
            facts->ties = kept;
        }
        f->facts = facts;
    }
}
