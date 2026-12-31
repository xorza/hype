#include "loan_call.h"
#include "base/arena.h"
#include "loans.h"
#include "same_regions.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/associated.h"
#include "sema/types/associated_regions.h"
#include "sema/types/regions.h"
#include "sema/types/type.h"
#include <assert.h>

typedef enum { NOT_HELD, LENT_ONLY, HANDED } ParamUse;

static ParamUse strongest(ParamUse a, ParamUse b) {
    return a > b ? a : b;
}
static ParamUse holding(Type type, const Parameter *p) {
    bool lent = false;
    while (element_if_any(type)) {
        lent = lent || type.kind == SHARED_REF;
        type = *element_of(type);
    }
    ParamUse held = NOT_HELD;
    if (type.kind == TYPE_PARAM) {
        if (parameter_if_any(type) == p) {
            held = HANDED;
        } else if (type_parameter(type)->projection) {
            held = holding(projection_owner(parameter_if_any(type)), p);
        }
    } else if (type.kind == FUNCTION_TYPE) {
        held = holding(signature_of(type)->result, p);
    } else if (type.kind == TUPLE_TYPE || is_closure(type)) {
        for (size_t i = 0; i < named_record(type)->count && held != HANDED; ++i) {
            held = strongest(held, holding(named_record(type)->members[i].type, p));
        }
    } else if (record_if_any(type) || type.kind == DYN_TYPE) {
        const Generics args =
            record_if_any(type) ? named_record(type)->generics : object_bound(type)->args;
        for (size_t i = record_if_any(type) ? 0U : 1U; i < args.count && held != HANDED; ++i) {
            held = strongest(held, holding(args.args[i].type, p));
        }
    }
    return lent && held == HANDED ? LENT_ONLY : held;
}
bool holds_parameter(Type type, const Parameter *parameter) {
    return holding(type, parameter) != NOT_HELD;
}
bool handed_parameter(const Function *f, const Parameter *parameter) {
    for (size_t j = 0; j < f->arity; ++j) {
        if (holding(f->params[j].type, parameter) == HANDED) {
            return true;
        }
    }
    return false;
}

typedef struct {
    Loans *loans;
    Contract contract;
    Lifetime **groups;
    const Instruction *call;
} InstanceRegions;

// Each reference in a type argument belongs to one region for this call. A write
// through an invariant argument can therefore reach every other occurrence.
static InstanceRegions instance_regions(Loans *loans, Contract contract, const SameRegions *same,
                                        const Instruction *call) {
    const Generics args = contract.arguments;
    Lifetime **groups = (Lifetime **)NEW(loans->scratch, Lifetime *, args.count);
    for (size_t i = 0; i < args.count; ++i) {
        const size_t count = region_count(args.args[i].type);
        groups[i] = count ? new_lifetimes(loans, count) : NULL;
    }
    for (const RegionJoin *join = same->joins; join; join = join->next) {
        Lifetime *left =
            join->constant ? &loans->constant : &groups[join->left.argument][join->left.position];
        Lifetime *right = &groups[join->right.argument][join->right.position];
        relate(loans, left, right, true, call);
    }
    return (InstanceRegions){.loans = loans, .contract = contract, .groups = groups, .call = call};
}

typedef enum { INPUT, OUTPUT } Side;
static void hidden_arguments(InstanceRegions instance, Lifetime *into, Side side) {
    const Generics args = instance.contract.arguments;
    Loans *loans = instance.loans;
    for (size_t i = 0; i < args.count; ++i) {
        if (side == INPUT && !handed_parameter(instance.contract.declaration, args.params[i])) {
            continue;
        }
        Type type = args.args[i].type;
        const size_t count = region_count(type);
        for (size_t j = 0; j < count; ++j) {
            add_constraint(loans, &instance.groups[i][j], into, instance.call);
        }
        if (instance.call) {
            for (size_t j = 0; j < loans->param_count; ++j) {
                const ParamRegion p = loans->params[j];
                if (holds_parameter(type, p.parameter)) {
                    add_constraint(loans, p.region, into, instance.call);
                }
            }
        }
    }
}

static void relate_declared(InstanceRegions instance, Type pattern, Operand operand, Side side) {
    if (operand.slot == SIZE_MAX) {
        return;
    }
    const Generics args = instance.contract.arguments;
    Loans *loans = instance.loans;
    const size_t count = region_count(operand.type);
    for (size_t j = 0; j < count; ++j) {
        const SourceRegion source =
            mapped_region(loans->scratch, declared_region(pattern, operand.type, j), args);
        const RegionInfo info = region_info(operand.type, j);
        Lifetime *own = argument_lifetime(loans, operand, j, instance.call);
        if (!source.parameter && source.position != SIZE_MAX) {
            if (info.hides && (side == OUTPUT || info.invariant)) {
                hidden_arguments(instance, own, side);
            }
            continue;
        }
        for (const SourceRegion *part = &source; part; part = part->next) {
            Lifetime *of = &loans->constant;
            if (part->parameter) {
                const size_t index = part->parameter->index;
                if (index >= args.count || args.params[index] != part->parameter ||
                    part->position >= region_count(args.args[index].type)) {
                    continue;
                }
                of = &instance.groups[index][part->position];
            }
            if (side == INPUT) {
                relate(loans, own, of, info.invariant, instance.call);
            } else {
                relate(loans, of, own, info.invariant && instance.call, instance.call);
            }
        }
    }
}

void assume_contract(Loans *loans, Contract contract) {
    const SameRegions same = same_regions(loans->arena, loans->scratch, contract.arguments);
    const InstanceRegions instance = instance_regions(loans, contract, &same, NULL);
    const Function *decl = contract.declaration;
    for (size_t slot = 0; slot <= loans->function->arity; ++slot) {
        const Type pattern = slot ? decl->params[slot - 1].type : decl->result;
        const Operand value = {.type = loans->locals[slot].local->type, .slot = slot};
        const Side side = slot ? INPUT : OUTPUT;
        relate_declared(instance, pattern, value, side);
    }
}

static void indirect(Loans *loans, const Instruction *call, const Function *f) {
    const Operand called = call->args[0];
    if (called.slot == SIZE_MAX || !f->given_count) {
        return;
    }
    const size_t start = given_start(called.type);
    for (size_t i = 0; i < f->given_count; ++i) {
        const RegionPart in = signature_part(f, f->given[i]);
        const Type type = in.nth ? f->params[in.nth - 1].type : f->result;
        Lifetime *kept = argument_lifetime(loans, called, start + i, call);
        const bool invariant = region_info(type, in.position).invariant;
        if (in.nth) {
            const Operand arg = call->args[in.nth];
            relate(loans, argument_lifetime(loans, arg, in.position, call), kept, invariant, call);
        } else {
            Lifetime *out = place_lifetime(loans, call->dest, call->field, in.position, call);
            relate(loans, kept, out, invariant, call);
        }
    }
}

// Whether two regions are one where a value of the one is given back as the other's: both are
// exact, and two references', whose regions are one where they are the same reference, are of one
// type.
static bool may_be_one(RegionInfo a, RegionInfo b) {
    return a.invariant && b.invariant &&
           (!reference(a.of) || !reference(b.of) || same_type(a.of, b.of));
}
// What the region at `position` of a parameter of the type `type`, declared as `declared`, is to
// `result`, one that the signature writes, for a caller and for the body alike. An exact one of a
// value that the caller gives away is the result's own, where it may be: nothing else tells the
// body what may be stored in what it gives back.
Tie source_tie(const Binding *source, Type declared, Type type, size_t position,
               RegionInfo result) {
    if (source->source == NO_BORROW) {
        return TIE_NONE;
    }
    if (reference(type)) {
        return (source->source == BORROW_PARAM) == (position == 0) ? TIE_OUTLIVES : TIE_NONE;
    }
    const SourceRegion by = declared_region(declared, type, position);
    const bool written = !by.parameter && by.position != SIZE_MAX;
    return written && may_be_one(region_info(type, position), result) ? TIE_SAME : TIE_OUTLIVES;
}

static void relate_sources(Loans *loans, const Instruction *call, const Function *f,
                           size_t position) {
    Lifetime *into = place_lifetime(loans, call->dest, call->field, position, call);
    const RegionInfo result = region_info(f->result, position);
    const size_t start = call_by_value(call) ? 1U : 0U;
    for (size_t i = 0; i < f->arity; ++i) {
        const Binding *b = &f->params[i];
        if (b->source == NO_BORROW) {
            continue;
        }
        const Operand arg = call->args[start + i];
        if (arg.slot == SIZE_MAX) {
            continue;
        }
        const Type declared = f->origin ? f->origin->params[i].type : b->type;
        const size_t count = region_count(arg.type);
        for (size_t j = 0; j < count; ++j) {
            const Tie tie = source_tie(b, declared, arg.type, j, result);
            if (tie != TIE_NONE) {
                relate(loans, argument_lifetime(loans, arg, j, call), into, tie == TIE_SAME, call);
            }
        }
        if (reference(arg.type) && b->source == BORROW_PARAM) {
            continue;
        }
        for (size_t j = 0; j < loans->param_count; ++j) {
            const ParamRegion p = loans->params[j];
            if (holds_parameter(arg.type, p.parameter)) {
                add_constraint(loans, p.region, into, call);
            }
        }
    }
}

void constrain_call(Loans *loans, const Instruction *call) {
    Function *f = call->data.call.callee;
    const bool by_value = call_by_value(call);
    if (by_value) {
        indirect(loans, call, f);
    } else if (f->origin) {
        const Contract contract = {.declaration = f->origin, .arguments = f->generics};
        const SameRegions *same = kept_same(loans, &f->same, f->generics, call);
        const InstanceRegions instance = instance_regions(loans, contract, same, call);
        for (size_t j = 0; j < f->arity; ++j) {
            relate_declared(instance, f->origin->params[j].type, call->args[j], INPUT);
        }
        const Operand out = {.type = f->result, .slot = call->dest, .field = call->field};
        relate_declared(instance, f->origin->result, out, OUTPUT);
    }
    const size_t count = region_count(f->result);
    for (size_t j = 0; j < count; ++j) {
        if (by_value && given_region(f, j)) {
            continue;
        }
        if (!by_value && f->origin) {
            const SourceRegion key = declared_region(f->origin->result, f->result, j);
            if (key.parameter || key.position == SIZE_MAX) {
                continue;
            }
        }
        relate_sources(loans, call, f, j);
    }
}
