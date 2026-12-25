#include "effect_holds.h"
#include "regions.h"
#include <assert.h>

bool declares_effect(const Function *f, const Trait *effect) {
    for (size_t i = 0; i < f->effects.count; i++) {
        if (f->effects.items[i].trait == effect) {
            return true;
        }
    }
    return false;
}

static bool written(const Function *body, const Parameter *p) {
    const Function *f = body->enclosing ? body->enclosing : body;
    return p->projection || p->index < f->generics.count - f->effects.direct;
}

typedef struct Reading Reading;
struct Reading {
    const Item *item;
    const Reading *outer;
};
typedef struct {
    const Function *body;
    EffectQuery query;
    const Trait *effect;
} Search;

static bool contains(Type type, Search search, bool argument, const Reading *seen);

static bool includes(const Reading *seen, const Item *item) {
    for (const Reading *p = seen; p; p = p->outer) {
        if (p->item == item) {
            return true;
        }
    }
    return false;
}

static bool arguments_hold(Generics args, Search search, bool argument, const Reading *seen) {
    for (size_t i = 0; i < args.count; ++i) {
        if (contains(args.args[i].type, search, argument, seen)) {
            return true;
        }
    }
    return false;
}

static bool trait_asks(const Trait *trait, Search search, const Reading *seen) {
    if (is_effect(trait)) {
        return trait == search.effect;
    }
    if (includes(seen, trait->item)) {
        return false;
    }
    const Reading reading = {trait->item, seen};
    for (const Function *f = trait->methods; f; f = f->next_method) {
        if (declares_effect(f, search.effect) || contains(f->result, search, false, &reading)) {
            return true;
        }
    }
    for (const Bound *b = trait->supers; b; b = b->next) {
        if (arguments_hold(trait_arguments(b), search, false, &reading) ||
            trait_asks(b->trait, search, &reading)) {
            return true;
        }
    }
    return false;
}

static bool fields_hold(const Record *record, Search search, bool argument, const Reading *seen) {
    for (size_t i = 0; i < record->count; ++i) {
        if (contains(record->members[i].type, search, argument, seen)) {
            return true;
        }
    }
    return false;
}

// A parameter written in a field declaration belongs to the record. Only an argument
// can bring a parameter of the caller, but an associated type can hide any value.
static bool contains(Type type, Search search, bool argument, const Reading *seen) {
    while (element_if_any(type)) {
        type = *element_of(type);
    }
    if (type.kind == TYPE_PARAM) {
        const Parameter *p = parameter_if_any(type);
        return p->projection ||
               (argument && (search.query != HAS_PARAMETER || written(search.body, p)));
    }
    if (type.kind == FUNCTION_TYPE) {
        return search.effect ? contains(signature_of(type)->result, search, false, seen)
                             : search.query != HAS_PARAMETER;
    }
    if (type.kind == DYN_TYPE) {
        const Bound *bound = object_bound(type);
        if (search.effect) {
            return trait_asks(bound->trait, search, seen) ||
                   arguments_hold(trait_arguments(bound), search, false, seen);
        }
        return search.query == MAY_HOLD || (search.query == MAY_CALL && !is_effect(bound->trait));
    }
    const Record *r = record_if_any(type);
    if (!r) {
        return false;
    }
    if (r->closure && !search.effect && search.query != HAS_PARAMETER) {
        return true;
    }
    if (r->closure || type.kind == TUPLE_TYPE) {
        return fields_hold(r, search, argument, seen);
    }
    if (arguments_hold(r->generics, search, argument, seen)) {
        return true;
    }
    if (includes(seen, r->item)) {
        return false;
    }
    const Reading reading = {r->item, seen};
    return fields_hold(r->item->value.record, search, false, &reading);
}

bool holds_value(const Function *body, Type type, EffectQuery query) {
    return contains(type, (Search){.body = body, .query = query}, true, NULL);
}

typedef struct {
    Arena *arena;
    Search search;
    const EffectHold *first;
} Holds;

static void add(Holds *h, size_t region, size_t of) {
    EffectHold *hold = NEW(h->arena, EffectHold, 1);
    *hold = (EffectHold){.region = region, .of = of, .next = h->first};
    h->first = hold;
}

static void enclose(Holds *h, size_t outer, const EffectHold *stop) {
    for (const EffectHold *v = h->first; v != stop; v = v->next) {
        const EffectHold *p = h->first;
        while (p != stop && (p->region != outer || p->of != v->of)) {
            p = p->next;
        }
        if (p == stop) {
            add(h, outer, v->of);
        }
    }
}

// References given by a type argument have their own region. All others in a
// function's result follow the region of its captures.
static size_t result_region(const Function *f, size_t first, size_t position) {
    if (position == SIZE_MAX) {
        return SIZE_MAX;
    }
    for (size_t i = 0; i < f->given_count; i++) {
        if (f->given[i] == position) {
            return first + 1 + i;
        }
    }
    return first;
}

static size_t walk(Holds *h, Type type, size_t first) {
    const EffectHold *stop = h->first;
    if (type.kind == TYPE_PARAM) {
        if (written(h->search.body, parameter_if_any(type))) {
            add(h, SIZE_MAX, SIZE_MAX);
        }
        return first;
    }
    if (reference(type)) {
        const size_t next = walk(h, *element_of(type), first + 1);
        enclose(h, first, stop);
        return next;
    }
    if (element_if_any(type)) {
        return walk(h, *element_of(type), first);
    }
    if (type.kind == FUNCTION_TYPE) {
        const Function *f = signature_of(type);
        Holds result = {.arena = h->arena, .search = h->search};
        (void)walk(&result, f->result, 0);
        for (const EffectHold *v = result.first; v; v = v->next) {
            add(h, result_region(f, first, v->region), result_region(f, first, v->of));
        }
        enclose(h, first, stop);
        return first + 1 + f->given_count;
    }
    if (type.kind == TUPLE_TYPE || is_closure(type)) {
        const Record *r = record_of(type);
        for (size_t i = 0; i < r->count; i++) {
            const Member *m = &r->members[i];
            if (m->capture && m->capture->effect) {
                first += region_count(m->type);
            } else {
                first = walk(h, m->type, first);
            }
        }
        return first;
    }
    size_t next = first;
    Generics args = {0};
    if (type.kind == DYN_TYPE) {
        const Bound *bound = object_bound(type);
        args = trait_arguments(bound);
        if (trait_asks(bound->trait, h->search, NULL)) {
            add(h, first, first);
        }
        ++next;
    } else if (record_if_any(type)) {
        const Record *r = record_of(type);
        args = r->generics;
        if (own_region(type)) {
            const Reading root = {.item = r->item};
            if (fields_hold(r->item->value.record, h->search, false, &root)) {
                add(h, first, first);
            }
            ++next;
        }
    } else {
        return first;
    }
    const bool encloses = next != first;
    for (size_t i = 0; i < args.count; ++i) {
        next = walk(h, args.args[i].type, next);
    }
    if (encloses) {
        enclose(h, first, stop);
    }
    return next;
}

const EffectHold *effect_holds(Arena *arena, const Function *body, const Trait *effect, Type type) {
    Holds h = {.arena = arena, .search = {.body = body, .effect = effect}};
    const size_t count = walk(&h, type, 0);
    assert(count == region_count(type));
    (void)count;
    return h.first;
}
