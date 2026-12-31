#include "named_values.h"
#include "associated.h"
#include "base/arena.h"
#include "instance.h"
#include "sema/check/circle.h"
#include "sema/check/comptime.h"
#include "sema/check/expr.h"
#include "sema/check/inference.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/type_name.h"
#include "syntax/node.h"
#include "type.h"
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
    // A name for a type, whose declaration may name others.
    const KeptType *alias;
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
Type declared_as(Checker *c, const Node *at, TypeReader read, NamesInType *names) {
    // What a header itself names is refused, and what a type kept beside it names is told of there.
    if (has_read(c->checked, NAMES_READ) || (c->reading_header && !c->kept)) {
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
                                              .value_type = type,
                                              .symbol = symbol},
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
void prepare_substitution(Checked *checked) {
    NamedValues *named = &checked->named;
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
        // It takes no type, so what it is told of elsewhere is told of there.
        if (named_type(&inner, constant->item, constant->item->node).kind == UNKNOWN) {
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
        g.args[param->index] = literal_argument(&inner, e);
        return true;
    }
    if (!ref->told) {
        check_error(&inner, ref->at, expected_value(c->arena, param->value_type));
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
    NamedSymbol *first, **tail;
    size_t count;
} Ranking;
static void rank_value(Ranking *r, const Parameter *parameter) {
    NamedSymbol *symbol = parameter ? parameter->symbol : NULL;
    if (symbol && !symbol->rank) {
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
static NamedSymbol *unrank(NamedSymbol *symbol) {
    NamedSymbol *next = symbol->ranked;
    symbol->rank = 0;
    symbol->placed = false;
    symbol->ranked = NULL;
    return next;
}
void see_name(Checker *c, const KeptType *name) {
    if (c->collect && name->references) {
        (void)link_ref(c, (ValueRef){.alias = name});
    }
}
void see_brought(Checker *c, Type type) {
    if (!c->collect) {
        return;
    }
    Ranking ranking = {0};
    ranking.tail = &ranking.first;
    rank_type(&ranking, type);
    if (ranking.first) {
        (void)link_ref(c, (ValueRef){0});
    }
    for (NamedSymbol *symbol = ranking.first; symbol; symbol = unrank(symbol)) {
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
    Ranking ranking = {0};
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
    for (NamedSymbol *symbol = ranking.first; symbol; symbol = unrank(symbol)) {
        // One that a default brings is told of where it is first named.
        if (!symbol->placed) {
            assert(n < count);
            places[n] = (Occurrence){.first = symbol->rank, .order = n, .ref = symbol->place};
            ++n;
        }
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
void read_kept(Checker *c, KeptType *kept, const Node *at, TypeReader read) {
    assert(!kept->is_read);
    RunningType running;
    begin_type(c->checked, &running, kept);
    NamesInType found = {0};
    const size_t before = c->syntax->error_count;
    kept->type = right_whole(declared_as(c, at, read, &found));
    kept->references = found.first;
    end_type(c->checked, &running);
    kept->is_read = !unread(c, before);
}
Type settle_kept(Checked *checked, KeptType *kept) {
    if (kept->is_settled || !kept->references || !has_read(checked, NAMES_READ)) {
        return kept->type;
    }
    RunningType running;
    begin_type(checked, &running, kept);
    Checker inner = {.checked = checked, .arena = checked->program->arena, .kept = &kept->names};
    kept->type = with_values(&inner, kept->references, kept->type);
    kept->is_settled = true;
    end_type(checked, &running);
    return kept->type;
}
