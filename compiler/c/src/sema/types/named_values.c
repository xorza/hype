#include "named_values.h"
#include "instance.h"
#include "sema/check/comptime.h"
#include "sema/check/inference.h"
#include "sema/resolve/traits.h"
#include <assert.h>
#include <stdlib.h>

typedef struct NamedSymbol NamedSymbol;
struct NamedSymbol {
    Parameter parameter;
    Constant *constant;
    NamedSymbol *next, *previous;
    // Where it is named first.
    ValueRef *place;
    // Its place among those of the type whose values are computed, from 1 on, and the one after it.
    size_t rank;
    NamedSymbol *ranked;
    bool placed;
};
struct ValueRef {
    NamedSymbol *symbol;
    Module *module;
    const Node *at;
    Constant *alias;
    ValueRef *next;
    // On the first reference in a declaration, while looking through type names.
    ValueRef *following;
    bool queued;
    bool told;
};
static ValueRef *link_ref(Checker *c, ValueRef ref) {
    ValueRef *r = NEW(c->arena, ValueRef, 1);
    *r = ref;
    NamesInType *names = c->collect ? c->collect : &c->checked->named.in_headers;
    if (names->last) {
        names->last->next = r;
    } else {
        names->first = r;
    }
    names->last = r;
    return r;
}
Type declared_as(Checker *c, const Node *at, Type (*read)(Checker *c, const Node *at),
                 NamesInType *names) {
    // What a header itself names is refused, and what a type kept beside it names is told of there.
    if (!c->checked->named.collecting || (c->reading_header && !c->kept)) {
        return read(c, at);
    }
    NamesInType *outer = c->collect;
    c->collect = names;
    const Type type = read(c, at);
    c->collect = outer;
    return type;
}
Type right_whole(Type type) {
    // One that is unknown may say what it would hold.
    return type.kind != UNKNOWN && holds_error(type, 0) ? unknown_type() : type;
}
Argument value_parameter(Checker *c, Constant *constant, const Node *at, Type type) {
    NamedSymbol *symbol = constant->symbols;
    while (symbol && !same_type(symbol->parameter.value_type, type)) {
        symbol = symbol->next;
    }
    if (!symbol) {
        NamedSymbol *previous = c->checked->named.last;
        const size_t index = previous ? previous->parameter.index + 1 : 0;
        symbol = NEW(c->arena, NamedSymbol, 1);
        *symbol = (NamedSymbol){.constant = constant,
                                .parameter = {.name = constant->item->name,
                                              .node = at,
                                              .index = index,
                                              .value_type = type},
                                .next = constant->symbols,
                                .previous = previous};
        c->checked->named.last = symbol;
        constant->symbols = symbol;
    }
    ValueRef *place = link_ref(c, (ValueRef){.module = c->module, .at = at, .symbol = symbol});
    if (!symbol->place) {
        symbol->place = place;
    }
    return (Argument){.type = type, .symbol = &symbol->parameter};
}
void see_alias(Checker *c, Constant *name) {
    (void)link_ref(c, (ValueRef){.alias = name});
}
void see_default(Checker *c) {
    (void)link_ref(c, (ValueRef){0});
}
void prepare_substitution(Checked *checked) {
    NamedValues *named = &checked->named;
    named->collecting = false;
    if (!named->last) {
        return;
    }
    Arena *arena = checked->program->arena;
    size_t count = named->last->parameter.index + 1;
    Generics g = {.params = (Parameter **)NEW(arena, Parameter *, count), .count = count};
    for (NamedSymbol *symbol = named->last; symbol; symbol = symbol->previous) {
        size_t index = symbol->parameter.index;
        g.params[index] = &symbol->parameter;
    }
    named->values = fresh_arguments(arena, g);
}
static bool compute_ref(Checker *c, ValueRef *ref) {
    NamedSymbol *symbol = ref->symbol;
    Parameter *param = &symbol->parameter;
    Generics g = c->checked->named.values;
    assert(param->index < g.count);
    if (g.args[param->index].type.kind != UNKNOWN) {
        return true;
    }
    assert(g.params[param->index] == param);
    Checker inner = *c;
    inner.module = ref->module;
    inner.syntax = ref->module->syntax;
    Constant *constant = symbol->constant;
    const Expr *e = NULL;
    if (constant->kind == TYPE_NAME) {
        settle_name(&inner, constant);
        if (constant->type.kind == UNKNOWN) {
            return false;
        }
    } else {
        compute_item(&inner, constant->item, ref->at);
        e = constant->value;
        if (!e || e->type.kind == UNKNOWN) {
            return false;
        }
    }
    if (e && e->kind == LITERAL && same_type(e->type, param->value_type)) {
        g.args[param->index] = (Argument){.type = e->type, .bits = e->value.bits};
        return true;
    }
    if (!ref->told) {
        check_error(
            &inner, ref->at,
            combine(
                c->arena, "expected a `", param->value_type.name,
                "`: an integer literal, a value parameter of the type, or a comptime value of it"));
        ref->told = true;
    }
    return false;
}

typedef struct {
    size_t first, order;
    ValueRef *ref;
} Occurrence;
static int by_first_use(const void *aa, const void *bb) {
    const Occurrence *a = aa, *b = bb;
    return a->first < b->first   ? -1
           : a->first > b->first ? 1
           : a->order < b->order ? -1
                                 : a->order > b->order;
}
typedef struct {
    const NamedValues *named;
    NamedSymbol *first, **tail;
    size_t count;
} Ranking;
static void rank_value(Ranking *r, const Parameter *parameter) {
    if (!parameter || parameter->index >= r->named->values.count ||
        r->named->values.params[parameter->index] != parameter) {
        return;
    }
    // A symbol starts with its parameter.
    NamedSymbol *symbol = (NamedSymbol *)r->named->values.params[parameter->index];
    if (!symbol->rank) {
        symbol->rank = ++r->count;
        *r->tail = symbol;
        r->tail = &symbol->ranked;
    }
}
static void rank_type(Ranking *r, Type ty) {
    if (element_if_any(ty)) {
        rank_type(r, *element_of(ty));
        rank_value(r, parameter_if_any(ty));
        return;
    }
    if (ty.kind == TUPLE_TYPE) {
        const Record *tuple = named_record(ty);
        for (size_t i = 0; i < tuple->count; i++) {
            rank_type(r, tuple->members[i].type);
        }
        return;
    }
    if (has_signature(ty)) {
        const Function *f = signature_of(ty);
        for (size_t i = 0; i < f->arity; i++) {
            rank_type(r, f->params[i].type);
        }
        rank_type(r, f->result);
        return;
    }
    Generics args = {0};
    if (record_if_any(ty)) {
        args = named_record(ty)->generics;
    } else if (bound_if_any(ty)) {
        args = object_bound(ty)->args;
    } else if (ty.kind == TYPE_PARAM && type_parameter(ty)->projection) {
        args = projection_goal(type_parameter(ty))->args;
    }
    for (size_t i = 0; i < args.count; i++) {
        rank_type(r, args.args[i].type);
        rank_value(r, args.args[i].symbol);
    }
}
// First the places in the type itself, then those in the names for types it mentions, one level at
// a time. Two names can name one another, so queue each declaration once.
static size_t queue_places(ValueRef *first) {
    size_t count = 0;
    first->queued = true;
    ValueRef *tail = first;
    for (ValueRef *head = first; head; head = head->following) {
        for (ValueRef *ref = head; ref; ref = ref->next) {
            count += ref->symbol != NULL;
            ValueRef *more = ref->alias ? ref->alias->references : NULL;
            if (more && !more->queued) {
                more->queued = true;
                tail->following = more;
                tail = more;
            }
        }
    }
    return count;
}
Type with_values(Checker *c, ValueRef *references, Type type) {
    if (!references) {
        return type;
    }
    const NamedValues *named = &c->checked->named;
    // An invalid type has lost its arguments. All the names written in it still
    // need checking, in order of first use across the declarations.
    const bool invalid = type.kind == UNKNOWN;
    Ranking ranking = {.named = named};
    ranking.tail = &ranking.first;
    if (!invalid) {
        rank_type(&ranking, type);
    }
    const size_t count = queue_places(references) + ranking.count;
    Occurrence *places = NEW(c->arena, Occurrence, count);
    size_t n = 0;
    // Save the order before computing anything. A value can ask for this same type.
    for (ValueRef *head = references; head;) {
        for (ValueRef *ref = head; ref; ref = ref->next) {
            NamedSymbol *symbol = ref->symbol;
            const size_t rank = !symbol ? 0 : invalid ? symbol->parameter.index + 1 : symbol->rank;
            if (rank) {
                assert(n < count);
                places[n] = (Occurrence){.first = rank, .order = n, .ref = ref};
                ++n;
                symbol->placed = !invalid;
            }
        }
        ValueRef *next = head->following;
        head->queued = false;
        head->following = NULL;
        head = next;
    }
    NamedSymbol *following = NULL;
    for (NamedSymbol *symbol = ranking.first; symbol; symbol = following) {
        following = symbol->ranked;
        // One that a default brings is told of where it is first named.
        if (!symbol->placed) {
            assert(n < count);
            places[n] = (Occurrence){.first = symbol->rank, .order = n, .ref = symbol->place};
            ++n;
        }
        symbol->rank = 0;
        symbol->placed = false;
        symbol->ranked = NULL;
    }
    if (!n) {
        return type;
    }
    if (n > 1) {
        qsort(places, n, sizeof(*places), by_first_use);
    }
    bool right = true;
    for (size_t i = 0; i < n; ++i) {
        right = compute_ref(c, places[i].ref) && right;
    }
    if (!right && c->kept) {
        c->kept->wrong_value = true;
    }
    return right ? substitute(c->arena, named->values, type) : unknown_type();
}

void settle_header_names(Checker *c) {
    for (ValueRef *ref = c->checked->named.in_headers.first; ref; ref = ref->next) {
        if (ref->symbol) {
            (void)compute_ref(c, ref);
        }
    }
}
void settle_name(Checker *c, Constant *name) {
    if (name->substituted || !name->references) {
        return;
    }
    assert(name->state == EVALUATED);
    name->state = EVALUATING;
    name->read_in = c->checked->computing;
    name->previous = c->checked->naming;
    c->checked->naming = name;
    Checker inner = {.checked = c->checked, .arena = c->arena, .kept = &name->names};
    name->type = with_values(&inner, name->references, name->type);
    name->substituted = true;
    c->checked->naming = name->previous;
    name->previous = NULL;
    name->state = EVALUATED;
}
