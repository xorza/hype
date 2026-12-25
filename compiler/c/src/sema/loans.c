#include "loans.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

static const Origin *insert(Arena *arena, const Origin *set, Origin value) {
    for (const Origin *p = set; p; p = p->next) {
        if (p->loan == value.loan && p->parameter == value.parameter && p->inner == value.inner &&
            p->depth == value.depth) {
            return set;
        }
    }
    Origin *next = NEW(arena, Origin, 1);
    *next = value;
    next->next = set;
    return next;
}
static const Origin *merge(Arena *arena, const Origin *set, const Origin *input) {
    if (!set || set == input) {
        return input;
    }
    for (const Origin *p = input; p; p = p->next) {
        set = insert(arena, set, *p);
    }
    return set;
}
static void set_value(Loans *loans, size_t slot, const Origin *origins) {
    Value *v = &loans->values[slot];
    if (origins && !v->origins) {
        assert(loans->count < loans->function->mir->count);
        v->index = loans->count;
        loans->active[loans->count++] = slot;
    } else if (!origins && v->origins) {
        const size_t last = loans->active[--loans->count];
        loans->active[v->index] = last;
        loans->values[last].index = v->index;
    }
    v->origins = origins;
}

static unsigned derefs(const Projection *field) {
    unsigned depth = 0;
    for (; field; field = field->parent) {
        if (field->kind == DEREF_PATH) {
            depth++;
        }
    }
    return depth;
}
static unsigned levels(Type type) {
    unsigned depth = 0;
    while (reference(type)) {
        ++depth;
        type = *type.element;
    }
    return depth + (holds_reference(type) ? 1U : 0U);
}
static const Origin *of_value(Loans *loans, const Origin *set, Operand op, unsigned skip,
                              unsigned add) {
    if (op.slot == SIZE_MAX || !holds_reference(op.type)) {
        return set;
    }
    const unsigned start = derefs(op.field) + skip;
    const unsigned limit = derefs(op.field) + levels(op.type);
    for (const Origin *p = loans->values[op.slot].origins; p; p = p->next) {
        if (p->depth >= start && p->depth < limit) {
            Origin value = *p;
            value.depth = add + p->depth - start;
            set = insert(loans->arena, set, value);
        }
    }
    return set;
}

static const Origin *borrowed(Loans *loans, const Instruction *i) {
    const Operand of = i->left;
    if (of.slot == SIZE_MAX) {
        return NULL;
    }
    const Origin *set = insert(loans->arena, NULL, (Origin){.loan = i});
    const unsigned depth = derefs(of.field);
    if (depth) {
        for (const Origin *p = loans->values[of.slot].origins; p; p = p->next) {
            if (p->depth + 1 == depth) {
                Origin value = *p;
                value.depth = 0;
                set = insert(loans->arena, set, value);
            }
        }
    }
    return of_value(loans, set, of, 0, 1);
}
static size_t param_depth(Type type, const Parameter *p) {
    size_t depth = 0;
    while (type.element) {
        if (reference(type)) {
            ++depth;
        }
        type = *type.element;
    }
    if (type.kind == TYPE_PARAM) {
        if (type.parameter == p) {
            return depth;
        }
        if (type.parameter->projection &&
            param_depth(projection_owner(type.parameter), p) != SIZE_MAX) {
            return depth;
        }
    }
    if (type.record) {
        const Record *r = type.record;
        const size_t count = type.kind == TUPLE_TYPE ? r->count : r->generics.count;
        for (size_t i = 0; i < count; i++) {
            const Type item =
                type.kind == TUPLE_TYPE ? r->members[i].type : r->generics.args[i].type;
            if (param_depth(item, p) != SIZE_MAX) {
                return depth;
            }
        }
    }
    return SIZE_MAX;
}
// The same type parameter can pass references between arguments through a mutable borrow.
static const Origin *relate_arguments(Loans *loans, const Instruction *i) {
    const Function *f = i->contract ? i->contract : i->callee;
    const Function *decl = f->origin;
    const Origin *result = NULL;
    for (size_t k = 0; k < f->generics.count; k++) {
        if (!holds_reference(f->generics.args[k].type)) {
            continue;
        }
        const Parameter *p = f->generics.params[k];
        const Origin *passed = NULL;
        for (size_t n = 0; n < f->arity; n++) {
            const size_t depth = param_depth(decl->params[n].type, p);
            if (depth != SIZE_MAX) {
                passed = of_value(loans, passed, i->args[n], (unsigned)depth, 0);
            }
        }
        if (!passed) {
            continue;
        }
        const size_t dest = param_depth(decl->result, p);
        if (dest != SIZE_MAX) {
            for (const Origin *o = passed; o; o = o->next) {
                Origin value = *o;
                value.depth += (unsigned)dest;
                result = insert(loans->arena, result, value);
            }
        }
        for (size_t n = 0; n < f->arity; n++) {
            Operand arg = i->args[n];
            if (arg.type.kind != MUT_REF || arg.slot == SIZE_MAX ||
                param_depth(decl->params[n].type, p) == SIZE_MAX) {
                continue;
            }
            for (const Origin *where = loans->values[arg.slot].origins; where;
                 where = where->next) {
                if (!where->depth && where->loan) {
                    const size_t owner = where->loan->left.slot;
                    if (holds_reference(loans->locals[owner]->type)) {
                        set_value(loans, owner,
                                  merge(loans->arena, loans->values[owner].origins, passed));
                    }
                }
            }
        }
    }
    return result;
}
static const Origin *origins_of(Loans *loans, const Instruction *i) {
    if (i->kind == ADDRESS) {
        return borrowed(loans, i);
    }
    const Origin *set = NULL;
    if (i->kind == COPY || i->kind == ERASE_TYPE || i->kind == UPCAST_TYPE || i->kind == TO_SLICE ||
        i->kind == CAST) {
        return of_value(loans, NULL, i->left, 0, 0);
    }
    if (i->kind == ASSEMBLE) {
        for (size_t n = 0; n < input_count(i); ++n) {
            set = of_value(loans, set, i->args[n], 0, 0);
        }
    }
    if (i->kind == INVOKE) {
        const Function *f = i->contract ? i->contract : i->callee;
        for (size_t n = 0; n < f->arity; ++n) {
            const Binding *b = &f->params[n];
            if (b->source != NO_BORROW) {
                const unsigned depth = b->source == BORROW_INNER ? 1U : 0U;
                set =
                    of_value(loans, set, i->args[n + (i->at->kind == CALL_FN ? 1U : 0U)], depth, 0);
            }
        }
    }
    return set;
}
static void step(Loans *loans, const Point *point, bool report) {
    const Instruction *i = point->instruction;
    if (report) {
        check_access(loans, i);
    }
    const bool storing =
        i->kind <= INVOKE && i->dest != SIZE_MAX && holds_reference(loans->locals[i->dest]->type);
    const Origin *set = i->kind == INVOKE && (i->contract ? i->contract : i->callee)->origin
                            ? relate_arguments(loans, i)
                            : NULL;
    if (storing) {
        set = merge(loans->arena, set, origins_of(loans, i));
        if (report && set) {
            check_store(loans, i, set);
        }
        if (i->field && !derefs(i->field)) {
            set = merge(loans->arena, loans->values[i->dest].origins, set);
        }
    }
    for (const LastUse *end = point->ends; end; end = end->next) {
        set_value(loans, end->slot, NULL);
    }
    if (storing && !derefs(i->field)) {
        set_value(loans, i->dest, point->kept ? set : NULL);
    }
}
static void pass(Loans *loans, Region *region, bool report) {
    while (loans->count) {
        set_value(loans, loans->active[loans->count - 1], NULL);
    }
    for (const Live *item = region->locals; item; item = item->next) {
        if (item->origins) {
            set_value(loans, item->slot, item->origins);
        }
    }
    for (size_t j = 0; j < region->count; j++) {
        step(loans, &region->points[j], report);
    }
}
static bool propagate(Loans *loans, const BasicBlock *target) {
    if (!target) {
        return false;
    }
    Region *region = &loans->regions[target->id];
    for (Live *item = region->locals; item; item = item->next) {
        if (item->incoming) {
            const Origin *before = item->origins;
            item->origins = merge(loans->arena, before, loans->values[item->slot].origins);
            if (before != item->origins) {
                region->pending = true;
            }
        }
    }
    region->pending = region->pending || !region->visited;
    return region->pending;
}
static void flow(Loans *loans) {
    const Function *f = loans->function;
    const Mir *mir = f->mir;
    Region *entry = loans->regions;
    entry->pending = true;
    for (Live *item = entry->locals; item; item = item->next) {
        if (item->incoming && item->slot && item->slot <= f->arity) {
            const Binding *b = &f->params[item->slot - 1];
            const unsigned count = levels(b->type);
            for (unsigned depth = 0; depth < count; depth++) {
                item->origins =
                    insert(loans->arena, item->origins,
                           (Origin){.parameter = b, .inner = depth != 0, .depth = depth});
            }
        }
    }
    // Each scheduled revisit adds a distinct parameter or loan at a live reference level.
    bool pending = true;
    while (pending) {
        pending = false;
        for (const BasicBlock *b = mir->blocks; b; b = b->next) {
            Region *region = &loans->regions[b->id];
            if (!region->pending) {
                continue;
            }
            region->pending = false;
            region->visited = true;
            pass(loans, region, false);
            pending |= propagate(loans, b->last->target);
            pending |= propagate(loans, b->last->other);
        }
    }
    for (size_t j = 0; j < mir->block_count; j++) {
        if (loans->regions[j].visited) {
            pass(loans, &loans->regions[j], true);
        }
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
void check_loans(Function *f, Arena *arena) {
    if (!f->body || f->origin || !uses_references(f->mir)) {
        return;
    }
    const ArenaMark mark = arena_mark(arena);
    const size_t count = f->mir->count;
    Loans loans = {.arena = arena,
                   .function = f,
                   .syntax = &f->module->syntax,
                   .locals = (const Local **)NEW(arena, const Local *, count),
                   .values = NEW(arena, Value, count),
                   .active = NEW(arena, size_t, count)};
    memset(loans.values, 0, count * sizeof(Value));
    for (const Local *l = f->mir->locals; l; l = l->next) {
        loans.locals[l->slot] = l;
    }
    const size_t before = loans.syntax->error_count;
    liveness(&loans);
    flow(&loans);
    if (loans.syntax->error_count != before) {
        f->invalid = true;
    } else {
        arena_rewind(arena, mark);
    }
}
