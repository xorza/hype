#include "loans.h"
#include "lower.h"
#include "regions.h"
#include <assert.h>
#include <string.h>

static const Origin *insert(Arena *arena, const Origin *set, Origin value) {
    for (const Origin *p = set; p; p = p->next) {
        if (p->loan == value.loan && p->parameter == value.parameter && p->inner == value.inner &&
            p->region == value.region) {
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

static const Origin *at_region(Loans *loans, const Origin *set, Operand op, size_t position,
                               size_t dest) {
    if (op.slot == SIZE_MAX || dest == SIZE_MAX) {
        return set;
    }
    size_t source = place_region(op.field, position);
    for (const Origin *p = loans->values[op.slot].origins; p; p = p->next) {
        if (p->region == source) {
            Origin o = *p;
            o.region = dest;
            set = insert(loans->arena, set, o);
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
    for (const Projection *field = of.field; field; field = field->parent) {
        if (field->kind == DEREF_PATH) {
            Operand through = of;
            through.field = field->parent;
            if (!pointer(field->container)) {
                set = at_region(loans, set, through, 0, 0);
            }
            break;
        }
    }
    const size_t count = region_count(of.type);
    for (size_t j = 0; j < count; j++) {
        set = at_region(loans, set, of, j, j + 1);
    }
    return set;
}
static const Origin *put_origins(Arena *arena, const Origin *set, const Origin *from,
                                 size_t position) {
    for (const Origin *p = from; p; p = p->next) {
        Origin value = *p;
        value.region = position;
        set = insert(arena, set, value);
    }
    return set;
}
static bool corresponds(Type pattern, Type type, size_t at, Generics args, SourceRegion key) {
    const SourceRegion source = declared_region(pattern, type, at, args);
    return source.parameter == key.parameter && source.position == key.position;
}
static void store_argument(Loans *loans, Operand arg, size_t position, const Origin *passed) {
    if (arg.slot == SIZE_MAX || !position) {
        return;
    }
    const size_t outer = place_region(arg.field, 0);
    for (const Origin *where = loans->values[arg.slot].origins; where; where = where->next) {
        if (where->region != outer || !where->loan) {
            continue;
        }
        const Operand of = where->loan->left;
        const size_t owner = of.slot;
        if (holds_reference(loans->locals[owner]->type)) {
            const size_t dest = place_region(of.field, position - 1);
            if (dest != SIZE_MAX) {
                set_value(loans, owner,
                          put_origins(loans->arena, loans->values[owner].origins, passed, dest));
            }
        }
    }
}
static const Origin *relate_arguments(Loans *loans, const Instruction *i) {
    const Function *f = i->contract ? i->contract : i->callee;
    const Function *decl = f->origin;
    const Origin *result = NULL;
    const size_t outputs = region_count(f->result);
    for (size_t k = 0; k < f->generics.count; k++) {
        const size_t count = region_count(f->generics.args[k].type);
        for (size_t pos = 0; pos < count; pos++) {
            const SourceRegion key = {f->generics.params[k], pos};
            const Origin *passed = NULL;
            for (size_t n = 0; n < f->arity; n++) {
                const Type type = f->params[n].type;
                const size_t regions = region_count(type);
                for (size_t j = 0; j < regions; j++) {
                    if (corresponds(decl->params[n].type, type, j, f->generics, key)) {
                        passed = at_region(loans, passed, i->args[n], j, 0);
                    }
                }
            }
            if (!passed) {
                continue;
            }
            for (size_t j = 0; j < outputs; j++) {
                if (corresponds(decl->result, f->result, j, f->generics, key)) {
                    result = put_origins(loans->arena, result, passed, j);
                }
            }
            for (size_t n = 0; n < f->arity; n++) {
                const Type input = decl->params[n].type;
                if (input.kind != MUT_REF || unsized(*input.element)) {
                    continue;
                }
                const Type type = f->params[n].type;
                const size_t regions = region_count(type);
                for (size_t j = 1; j < regions; j++) {
                    if (corresponds(input, type, j, f->generics, key)) {
                        store_argument(loans, i->args[n], j, passed);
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
    if (i->kind == COPY || i->kind == CAST || i->kind == TO_SLICE || i->kind == UPCAST_TYPE) {
        const size_t regions = region_count(i->left.type);
        for (size_t j = 0; j < regions; j++) {
            set = at_region(loans, set, i->left, j, j);
        }
    }
    if (i->kind == ERASE_TYPE) {
        if (i->at->kind == OWN && !promotable(i->at->first) && i->left.slot != SIZE_MAX) {
            set = insert(loans->arena, set, (Origin){.loan = i});
        }
        const size_t held = region_count(i->left.type);
        const size_t regions = region_count(written_type(i));
        const size_t first = reference(i->left.type) ? 1U : 0U;
        if (first) {
            set = at_region(loans, set, i->left, 0, 0);
        }
        for (size_t k = first; k < held; k++) {
            for (size_t j = first; j < regions; j++) {
                set = at_region(loans, set, i->left, k, j);
            }
        }
    }
    if (i->kind == ASSEMBLE) {
        const Type type = i->at->type;
        for (size_t n = 0; n < input_count(i); n++) {
            const Operand arg = i->args[n];
            const size_t regions = region_count(arg.type);
            for (size_t j = 0; j < regions; j++) {
                size_t out = j;
                if (type.record) {
                    const Member *field = &type.record->members[field_start(i->at) + n];
                    out = field_region(type, field, j);
                }
                set = at_region(loans, set, arg, j, out);
            }
        }
    }
    if (i->kind == INVOKE) {
        const Function *f = i->contract ? i->contract : i->callee;
        const size_t outputs = region_count(f->result);
        for (size_t n = 0; n < f->arity; n++) {
            const Binding *b = &f->params[n];
            if (b->source == NO_BORROW) {
                continue;
            }
            const Operand input = i->args[n + (i->at->kind == CALL_FN ? 1U : 0U)];
            const size_t start = b->source == BORROW_INNER ? 1U : 0U;
            const size_t end =
                b->source == BORROW_PARAM && reference(input.type) ? 1U : region_count(input.type);
            for (size_t j = 0; j < outputs; j++) {
                if (f->origin &&
                    !corresponds(f->origin->result, f->result, j, f->generics, (SourceRegion){0})) {
                    continue;
                }
                for (size_t k = start; k < end; k++) {
                    set = at_region(loans, set, input, k, j);
                }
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
            const Origin *into = loans->values[i->dest].origins;
            for (const Origin *p = set; p; p = p->next) {
                Origin value = *p;
                value.region = place_region(i->field, p->region);
                if (value.region != SIZE_MAX) {
                    into = insert(loans->arena, into, value);
                }
            }
            set = into;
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
            const size_t count = region_count(b->type);
            for (size_t depth = 0; depth < count; depth++) {
                item->origins =
                    insert(loans->arena, item->origins,
                           (Origin){.parameter = b, .inner = depth != 0, .region = depth});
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
void check_loans(const Flow *paths) {
    Function *f = paths->function;
    Arena *arena = paths->arena;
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
    liveness(&loans, paths->drops);
    flow(&loans);
    if (loans.syntax->error_count != before) {
        f->invalid = true;
    } else {
        arena_rewind(arena, mark);
    }
}
