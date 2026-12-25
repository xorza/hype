#include "effects.h"
#include "loans.h"
#include <assert.h>

typedef enum { MAY_CALL, MAY_HOLD, HAS_PARAMETER } Query;
typedef struct Reading Reading;
struct Reading {
    const Record *record;
    const Reading *outer;
};

// Only an argument can contribute a parameter of the caller. A parameter
// written in a field declaration belongs to the record being visited.
static bool contains(Type type, Query query, bool argument, const Reading *seen) {
    while (element_if_any(type)) {
        type = *element_of(type);
    }
    if (type.kind == TYPE_PARAM) {
        const Parameter *p = parameter_if_any(type);
        return argument && (query != HAS_PARAMETER || p->projection ||
                            (p->node && p->node->kind == N_TYPE_PARAM));
    }
    if (type.kind == FUNCTION_TYPE) {
        return query != HAS_PARAMETER;
    }
    if (type.kind == DYN_TYPE) {
        return query == MAY_HOLD || (query == MAY_CALL && !is_effect(object_bound(type)->trait));
    }
    const Record *r = record_if_any(type);
    if (!r) {
        return false;
    }
    if (r->closure && query != HAS_PARAMETER) {
        return true;
    }
    if (r->closure || type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < r->count; ++i) {
            if (contains(r->members[i].type, query, argument, seen)) {
                return true;
            }
        }
        return false;
    }
    for (size_t i = 0; i < r->generics.count; ++i) {
        if (contains(r->generics.args[i].type, query, argument, seen)) {
            return true;
        }
    }
    if (query == HAS_PARAMETER) {
        return false;
    }
    const Record *original = r->item->value.record;
    for (const Reading *p = seen; p; p = p->outer) {
        if (p->record == original) {
            return false;
        }
    }
    const Reading reading = {.record = original, .outer = seen};
    for (size_t i = 0; i < original->count; ++i) {
        if (contains(original->members[i].type, query, false, &reading)) {
            return true;
        }
    }
    return false;
}

typedef enum { OPERATION_ARGUMENT, IMPLEMENTATION_VALUE } Use;
typedef enum { NONE_HELD, HELD_BY_PARAMETER, HELD_BY_CALLER, USED_EFFECT } Held;
typedef struct Restriction Restriction;
struct Restriction {
    const Trait *effect;
    const Node *at;
    Use use;
    Held held;
    const char *name;
    Lifetime **regions;
    size_t count;
    Restriction *next;
};

static void restrict_value(Loans *loans, Restriction **list, Operand arg, const Trait *effect,
                           const Node *at, Use use) {
    const Query query = use == OPERATION_ARGUMENT ? MAY_CALL : MAY_HOLD;
    if (arg.slot == SIZE_MAX || !contains(arg.type, query, true, NULL)) {
        return;
    }
    const size_t count = region_count(arg.type);
    const bool parameter =
        use == IMPLEMENTATION_VALUE && contains(arg.type, HAS_PARAMETER, true, NULL);
    if (!count && !parameter) {
        return;
    }
    Restriction *r = NEW(loans->arena, Restriction, 1);
    *r = (Restriction){.effect = effect,
                       .at = at,
                       .use = use,
                       .next = *list,
                       .count = count,
                       .held = parameter ? HELD_BY_PARAMETER : NONE_HELD,
                       .regions = (Lifetime **)NEW(loans->arena, Lifetime *, count)};
    *list = r;
    for (size_t i = 0; i < count; ++i) {
        r->regions[i] = argument_lifetime(loans, arg, i);
    }
}

static const Trait *installed(const Instruction *i) {
    if (i->kind == ADDRESS && i->at->first && i->at->first->kind == BINDING) {
        return i->at->first->value.binding->effect;
    }
    return NULL;
}

static Restriction *restrictions(Loans *loans) {
    Restriction *list = NULL;
    for (const BasicBlock *b = loans->function->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            loans->at = i;
            if (i->kind == INVOKE && i->at->kind == CALL) {
                const Function *f =
                    i->data.call->contract ? i->data.call->contract : i->data.call->callee;
                const Trait *trait = f->trait;
                if (is_effect(trait) && trait->exclusive) {
                    for (size_t j = 1; j < i->data.call->arity; ++j) {
                        restrict_value(loans, &list, i->args[j], trait, i->at->node,
                                       OPERATION_ARGUMENT);
                    }
                }
            } else {
                const Trait *trait = installed(i);
                if (trait) {
                    restrict_value(loans, &list, i->args[0], trait, i->at->node,
                                   IMPLEMENTATION_VALUE);
                }
            }
        }
    }
    return list;
}

// The reference passed for an effect is copied. A closure can use that
// effect even when it has taken no loan on the caller's storage.
static void trace(Restriction *list, Lifetime *from, const Trait *effect, const char *name) {
    if (!from || from->slot == SIZE_MAX) {
        return;
    }
    const Held held = effect ? USED_EFFECT : name ? HELD_BY_CALLER : HELD_BY_PARAMETER;
    reach(from);
    for (Restriction *r = list; r; r = r->next) {
        if (r->held >= held || (effect && r->use == OPERATION_ARGUMENT && r->effect != effect)) {
            continue;
        }
        for (size_t j = 0; j < r->count; ++j) {
            if (r->regions[j]->visited == from) {
                r->held = held;
                r->name = name;
                break;
            }
        }
    }
    // A signature region may be searched again when checking the result.
    for (Lifetime *p = from; p; p = p->next) {
        p->visited = NULL;
    }
}

static void trace_given(Restriction *list, Lifetime *from, Type type, const Binding *binding) {
    if (!binding->effect && !contains(type, MAY_HOLD, true, NULL)) {
        return;
    }
    const size_t count = region_count(type);
    for (size_t i = 0; i < count; ++i) {
        trace(list, &from[i], binding->effect, binding->name);
    }
}

static void trace_inputs(Loans *loans, Restriction *list) {
    const Function *f = loans->function;
    for (size_t j = 0; j < f->arity; ++j) {
        const Binding *b = &f->params[j];
        const LocalInfo *local = &loans->locals[j + 1];
        if (!local->count) {
            continue;
        }
        if (!j && f->enclosing) {
            const Record *env = record_of(without_reference(b->type));
            size_t position = reference(b->type) ? 1U : 0U;
            for (size_t k = 0; k < env->count; ++k) {
                const Member *m = &env->members[k];
                trace_given(list, &local->regions[position], m->type, m->capture);
                position += region_count(m->type);
            }
            assert(position == local->count);
        } else {
            trace_given(list, local->regions, b->type, b);
        }
    }
    for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            const Trait *effect = installed(i);
            if (effect) {
                const LocalInfo *local = &loans->locals[i->dest];
                for (size_t j = 0; j < local->count; ++j) {
                    trace(list, &local->regions[j], effect, NULL);
                }
            } else if (i->kind == ERASE_TYPE && i->args[0].slot != SIZE_MAX &&
                       contains(i->args[0].type, HAS_PARAMETER, true, NULL)) {
                loans->at = i;
                const size_t count = region_count(i->at->type);
                for (size_t j = 0; j < count; ++j) {
                    trace(list, place_lifetime(loans, i->dest, i->field, j), NULL, NULL);
                }
            }
        }
    }
}

static void refused(Loans *loans, const Restriction *r) {
    if (r->held == NONE_HELD) {
        return;
    }
    Arena *arena = loans->arena;
    const char *effect = r->effect->item->name;
    const bool op = r->use == OPERATION_ARGUMENT;
    const char *why = NULL;
    if (r->held == USED_EFFECT) {
        why = op ? combine(arena, "what is passed here uses `", effect, "`")
                 : "this holds what uses an effect";
    } else {
        const char *what =
            r->name ? combine(arena, "what `", r->name, "` holds") : "a value of a type parameter";
        why = op ? combine(arena, what, " may be a closure that uses `",
                           combine(arena, effect, "`", ""))
                 : combine(arena, what, " may use an effect", "");
    }
    const char *reason = op ? combine(arena, ", and an operation of `", effect,
                                      "` changes its implementation as it runs")
                            : combine(arena, ", and an implementation of `", effect, "` uses none");
    diagnose(loans->syntax,
             (Problem){.span = span_of(r->at), .text = combine(arena, why, reason, "")});
}

void check_effects(Loans *loans) {
    Restriction *list = restrictions(loans);
    if (list) {
        trace_inputs(loans, list);
        for (const Restriction *r = list; r; r = r->next) {
            refused(loans, r);
        }
    }
}
