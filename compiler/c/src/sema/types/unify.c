#include "unify.h"
#include "associated.h"
#include "base/arena.h"
#include "base/intern.h"
#include "instance.h"
#include "layout.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "stated.h"
#include "syntax/node.h"
#include "type.h"
#include <assert.h>
#include <string.h>

bool open_argument(Argument arg) {
    return (arg.symbol && arg.symbol->inferred) || arg.type.open;
}

bool open_arguments(Generics args) {
    for (size_t i = 0; i < args.count; i++) {
        if (open_argument(args.args[i])) {
            return true;
        }
    }
    return false;
}

Argument open_parameter(Arena *arena, const Parameter *p, Variable *v) {
    if (p->node->kind == N_VALUE_PARAM) {
        Parameter *placeholder = NEW(arena, Parameter, 1);
        *placeholder =
            (Parameter){.name = "_", .node = p->node, .value_type = p->value_type, .inferred = v};
        return (Argument){.type = p->value_type, .symbol = placeholder};
    }
    return (Argument){.type = {.kind = INFER_TYPE, .name = "_", .open = true, .data.variable = v}};
}

static bool failed_value(const Parameter *parameter) {
    const Variable *v = parameter ? parameter->inferred : NULL;
    return v && v->assigned.name && v->assigned.kind == UNKNOWN;
}

Argument resolve_value(Argument arg) {
    while (arg.symbol && arg.symbol->inferred && arg.symbol->inferred->value.type.kind != UNKNOWN) {
        arg = arg.symbol->inferred->value;
    }
    // One that was given up on is of no value, as a type is that was.
    return failed_value(arg.symbol) ? (Argument){.type = unknown_type()} : arg;
}

typedef struct {
    Type left, right;
    const Side *left_side, *right_side;
} TypePair;

static bool pair_has(const void *value, const void *key) {
    const TypePair *a = value, *b = key;
    return a->left_side == b->left_side && a->right_side == b->right_side &&
           same_type(a->left, b->left) && same_type(a->right, b->right);
}

// Whether `left` and `right` are met for the first time.
static bool first_met(Unification mode, Type left, Type right) {
    const TypePair key = {
        .left = left, .right = right, .left_side = mode.left, .right_side = mode.right};
    const uint64_t hash = pointer_hash(
        pointer_hash(hashed(type_hash(left), type_hash(right)), mode.left), mode.right);
    Headers *headers = mode.headers;
    if (interned(&headers->unified, hash, pair_has, &key)) {
        return false;
    }
    TypePair *met = NEW(headers->arena, TypePair, 1);
    *met = key;
    intern(headers->arena, &headers->unified, hash, met);
    return true;
}

struct Assigned {
    Variable *variable;
    Assigned *before;
};

static void note_assigned(Headers *headers, Variable *v) {
    if (headers) {
        Assigned *last = NEW(headers->arena, Assigned, 1);
        *last = (Assigned){.variable = v, .before = headers->assigned};
        headers->assigned = last;
    }
}

void forget_since(Headers *headers, const Assigned *mark) {
    for (; headers->assigned != mark; headers->assigned = headers->assigned->before) {
        Variable *v = headers->assigned->variable;
        v->assigned = (Type){0};
        v->value = (Argument){0};
        v->side = NULL;
    }
}

struct OpenParameter {
    const Parameter *parameter;
    Variable variable;
    Argument argument;
    OpenParameter *next;
};

// What stands for the parameter `p` of `side`, which may be any type: a variable of its own.
static const Argument *parameter_slot(Headers *headers, Side *side, const Parameter *p) {
    const Argument *slot = argument_for(side->opened, p);
    if (slot) {
        return slot;
    }
    for (const OpenParameter *s = side->met; s; s = s->next) {
        if (s->parameter == p) {
            return &s->argument;
        }
    }
    OpenParameter *open = NEW(headers->arena, OpenParameter, 1);
    *open = (OpenParameter){
        .parameter = p, .variable = {.of_header = true, .sized = !p->unsized}, .next = side->met};
    open->argument = open_parameter(headers->arena, p, &open->variable);
    side->met = open;
    return &open->argument;
}

// Whether `type` may turn out to be any: one that the body around is still to find, an associated
// type, or an error.
static bool unknown_yet(Type type) {
    return type.kind == UNKNOWN || unbound_number(type) ||
           (type.kind == INFER_TYPE && !type.data.variable->of_header) ||
           (type.kind == TYPE_PARAM && type_parameter(type)->projection);
}

Type followed(Headers *headers, Side **side, Type type) {
    while (!unknown_yet(type)) {
        if (type.kind == TYPE_PARAM) {
            type = parameter_slot(headers, *side, type_parameter(type))->type;
        }
        if (type.kind != INFER_TYPE || !type.data.variable->assigned.name) {
            break;
        }
        *side = type.data.variable->side;
        type = type.data.variable->assigned;
    }
    return type;
}

static Argument followed_value(Headers *headers, Side *side, Argument arg) {
    // Only what a header leaves open is assigned, and that holds no value of another.
    if (arg.symbol && !arg.symbol->inferred) {
        arg = *parameter_slot(headers, side, arg.symbol);
    }
    return resolve_value(arg);
}

static bool same_value(Argument a, Argument b, Unification mode) {
    if (mode.headers) {
        a = followed_value(mode.headers, mode.left, a);
        b = followed_value(mode.headers, mode.right, b);
    } else {
        a = resolve_value(a);
        b = resolve_value(b);
    }
    if (a.type.kind == UNKNOWN || b.type.kind == UNKNOWN ||
        (a.symbol == b.symbol && a.bits == b.bits)) {
        return true;
    }
    for (size_t i = 0; i < 2; ++i) {
        const Argument one = i ? b : a, other = i ? a : b;
        if (one.symbol && one.symbol->inferred) {
            if (mode.action == ASSIGN_TYPES && (!mode.headers || one.symbol->inferred->of_header)) {
                one.symbol->inferred->value = other;
                note_assigned(mode.headers, one.symbol->inferred);
            }
            return true;
        }
    }
    return false;
}

Type root_of(Type type) {
    while (type.kind == INFER_TYPE || unbound_number(type)) {
        assert(type.data.variable);
        if (!type.data.variable->assigned.name) {
            break;
        }
        type = type.data.variable->assigned;
    }
    return type;
}

Type resolve_type(Arena *arena, Type type) {
    type = root_of(type);
    if (!type.open || type.kind == INFER_TYPE || unbound_number(type)) {
        return type;
    }
    return substitute(arena, (Generics){0}, type);
}

Generics variable_arguments(Type type) {
    if (type.kind == TYPE_PARAM) {
        return projection_goal(parameter_if_any(type))->args;
    }
    return bound_if_any(type) ? object_bound(type)->args : named_record(type)->generics;
}

// Whether what stands so many types deep in one that is found is no part of a type, as none is as
// deep.
bool too_deep(size_t depth) {
    return depth > TYPE_DEPTH_MAX;
}

bool holds_variable(Type type, const Variable *needle, size_t depth) {
    type = root_of(type);
    if (!type.open) {
        return false;
    }
    if (too_deep(depth)) {
        return true;
    }
    if (type.kind == INFER_TYPE || unbound_number(type)) {
        return type.data.variable == needle;
    }
    if (type.kind == TYPE_PARAM && type.open) {
        const Generics g = variable_arguments(type);
        for (size_t i = 0; i < g.count; ++i) {
            if (holds_variable(g.args[i].type, needle, depth + 1)) {
                return true;
            }
        }
        return false;
    }
    for (size_t i = 0; i < part_count(type); ++i) {
        if (holds_variable(type_part(type, i), needle, depth + 1)) {
            return true;
        }
    }
    return false;
}

// Whether `type` of `side` holds `needle`, by the walk `walk`: what that has been through is not
// gone through again.
static bool header_holds(Headers *headers, Side *side, Type type, const Variable *needle,
                         size_t depth, size_t walk) {
    if (too_deep(depth)) {
        return true;
    }
    while (type.kind == TYPE_PARAM || type.kind == INFER_TYPE) {
        if (unknown_yet(type)) {
            return false;
        }
        if (type.kind == TYPE_PARAM) {
            type = parameter_slot(headers, side, type_parameter(type))->type;
        }
        Variable *v = type.data.variable;
        if (v == needle || v->walk == walk || !v->assigned.name) {
            return v == needle;
        }
        v->walk = walk;
        side = v->side;
        type = v->assigned;
    }
    for (size_t i = 0; i < part_count(type); ++i) {
        if (header_holds(headers, side, type_part(type, i), needle, depth + 1, walk)) {
            return true;
        }
    }
    return false;
}

bool error_among(Generics args, size_t depth) {
    for (size_t i = 0; i < args.count; i++) {
        if (failed_value(args.args[i].symbol) || holds_error(args.args[i].type, depth)) {
            return true;
        }
    }
    return false;
}

bool holds_error(Type type, size_t depth) {
    type = root_of(type);
    if (type.kind == UNKNOWN || too_deep(depth)) {
        return true;
    }
    if (type.kind == INFER_TYPE || unbound_number(type)) {
        return false;
    }
    if (type.kind == TYPE_PARAM && type.open) {
        return error_among(variable_arguments(type), depth + 1);
    }
    for (size_t i = 0; i < part_count(type); ++i) {
        if (failed_value(part_value(type, i)) || holds_error(type_part(type, i), depth + 1)) {
            return true;
        }
    }
    return false;
}

static bool unify_arguments(Generics x, Generics y, size_t depth, Unification mode) {
    if (x.count != y.count) {
        return false;
    }
    for (size_t i = 0; i < x.count; i++) {
        if (!same_value(x.args[i], y.args[i], mode) ||
            !unify(x.args[i].type, y.args[i].type, depth, mode)) {
            return false;
        }
    }
    return true;
}

bool unify(Type a, Type b, size_t depth, Unification mode) {
    if (too_deep(depth)) {
        return false;
    }
    if (mode.headers) {
        a = followed(mode.headers, &mode.left, a);
        b = followed(mode.headers, &mode.right, b);
        if (unknown_yet(a) || unknown_yet(b)) {
            return true;
        }
    } else {
        a = root_of(a);
        b = root_of(b);
    }
    if (mode.action != MATCH_WRITTEN && (a.kind == UNKNOWN || b.kind == UNKNOWN)) {
        return true;
    }
    // A type that names a parameter is another type on another side, whose own it names.
    if (same_type(a, b) &&
        (mode.left == mode.right || a.kind == INFER_TYPE || !depends_on_arguments(a))) {
        return true;
    }
    if (a.kind == INFER_TYPE || b.kind == INFER_TYPE) {
        // Of two, what is found stands for what is expected: an error is told where the first is.
        const bool second =
            b.kind == INFER_TYPE &&
            (a.kind != INFER_TYPE || a.data.variable->sized || !b.data.variable->sized);
        Variable *v = second ? b.data.variable : a.data.variable;
        const Type value = second ? a : b;
        if (mode.action != ASSIGN_TYPES) {
            return true;
        }
        if (v->sized && unsized(value)) {
            return false;
        }
        Side *const side = second ? mode.left : mode.right;
        if (mode.headers ? header_holds(mode.headers, side, value, v, depth, ++mode.headers->walks)
                         : holds_variable(value, v, depth)) {
            return false;
        }
        v->assigned = value;
        v->side = side;
        note_assigned(mode.headers, v);
        return true;
    }
    if (mode.action == COMPATIBLE &&
        ((a.kind == TYPE_PARAM && a.open) || (b.kind == TYPE_PARAM && b.open))) {
        // An associated type of an argument that nothing states yet.
        return true;
    }
    if (unbound_number(a) || unbound_number(b)) {
        // Of two, that of what is expected stays, an error is told where the first is.
        const Type number = unbound_number(b) ? b : a;
        const Type other = unbound_number(b) ? a : b;
        if (other.kind != number.kind &&
            (number.kind == UNBOUND_FLOAT ? other.kind != FLOAT
                                          : other.kind != SIGNED && other.kind != UNSIGNED)) {
            return false;
        }
        if (mode.action == ASSIGN_TYPES) {
            number.data.variable->assigned = other;
        }
        return true;
    }
    if (a.kind != b.kind || a.threads != b.threads ||
        (!mode.headers && mode.action != MATCH_WRITTEN && !a.open && !b.open &&
         !holds_error(a, depth) && !holds_error(b, depth))) {
        return false;
    }
    if (mode.headers && !first_met(mode, a, b)) {
        return true;
    }
    if (element_if_any(a)) {
        if (!unify(*element_of(a), *element_of(b), depth + 1, mode)) {
            return false;
        }
        return a.kind != ARRAY_TYPE || same_value((Argument){.type = primitive("usize"),
                                                             .bits = array_length(a),
                                                             .symbol = parameter_if_any(a)},
                                                  (Argument){.type = primitive("usize"),
                                                             .bits = array_length(b),
                                                             .symbol = parameter_if_any(b)},
                                                  mode);
    }
    if (has_signature(a)) {
        const Function *x = signature_of(a), *y = signature_of(b);
        if (x->waits != y->waits || x->arity != y->arity ||
            x->effects.passed != y->effects.passed) {
            return false;
        }
        // Which parameters the result comes from is asked last, of what the rest binds.
        bool same_sources = true;
        for (size_t i = 0; i < x->arity; i++) {
            same_sources = same_sources && x->params[i].source == y->params[i].source;
            if (x->params[i].effect != y->params[i].effect ||
                !unify(x->params[i].type, y->params[i].type, depth + 1, mode)) {
                return false;
            }
        }
        if (!unify(x->result, y->result, depth + 1, mode)) {
            return false;
        }
        if (holds_error(a, depth) || holds_error(b, depth)) {
            // What comes from where is as little known as what is wrong.
            return true;
        }
        return same_sources &&
               (!mode.arena || same_given(signature_of(resolve_type(mode.arena, a)),
                                          signature_of(resolve_type(mode.arena, b))));
    }
    if (a.kind == TUPLE_TYPE) {
        if (named_record(a)->count != named_record(b)->count) {
            return false;
        }
        for (size_t i = 0; i < named_record(a)->count; i++) {
            const Member *x = &named_record(a)->members[i], *y = &named_record(b)->members[i];
            if (strcmp(x->name, y->name) != 0 || !unify(x->type, y->type, depth + 1, mode)) {
                return false;
            }
        }
        return true;
    }
    if (bound_if_any(a) ? !bound_if_any(b) || object_bound(a)->trait != object_bound(b)->trait ||
                              !same_stated(object_bound(a)->args, object_bound(b)->args)
                        : !record_if_any(a) || !record_if_any(b) ||
                              named_record(a)->item != named_record(b)->item) {
        return false;
    }
    const Generics x = bound_if_any(a) ? object_bound(a)->args : named_record(a)->generics;
    const Generics y = bound_if_any(b) ? object_bound(b)->args : named_record(b)->generics;
    return unify_arguments(x, y, depth + 1, mode);
}

Generics open_header(Arena *arena, Generics params) {
    Generics g = fresh_arguments(arena, params);
    if (g.count) {
        Variable *variables = NEW(arena, Variable, g.count);
        for (size_t i = 0; i < g.count; ++i) {
            variables[i] = (Variable){.of_header = true, .sized = !g.params[i]->unsized};
            g.args[i] = open_parameter(arena, g.params[i], &variables[i]);
        }
    }
    return g;
}

bool valid_header(const Implementation *impl) {
    for (size_t i = 0; i < impl->generics.count; ++i) {
        const Parameter *p = impl->generics.params[i];
        if (p->node->kind == N_VALUE_PARAM && p->invalid_bound) {
            return false;
        }
    }
    return true;
}

Side *side_of(Arena *arena, const Implementation *impl) {
    Side *side = NEW(arena, Side, 1);
    *side = (Side){.opened = open_header(arena, impl->generics)};
    return side;
}

bool unify_headers(Headers *headers, Side *left, Generics a, Side *right, Generics b) {
    headers->unified = (Interner){0};
    return unify_arguments(
        a, b, 0,
        (Unification){.action = ASSIGN_TYPES, .headers = headers, .left = left, .right = right});
}

bool overlapping_headers(Memory *memory, const Implementation *a, const Implementation *b) {
    if (!valid_header(a) || !valid_header(b)) {
        return false;
    }
    // Both sides can bind a parameter, as in `Pair<T, u8>` and `Pair<i32, U>`.
    Arena scratch = {.memory = memory};
    Headers headers = {.arena = &scratch};
    const bool overlap = unify_headers(&headers, side_of(&scratch, a), a->header.args,
                                       side_of(&scratch, b), b->header.args);
    arena_clear(&scratch);
    return overlap;
}

// An impl may spell out references that the trait puts into a `fn` through a type parameter.
bool written_alike(Type a, Type b) {
    return unify(a, b, 0, (Unification){.action = MATCH_WRITTEN});
}

bool equate(Arena *arena, Type left, Type right) {
    return unify(left, right, 0, (Unification){.action = ASSIGN_TYPES, .arena = arena});
}

static bool mentions_any(Generics args, const Parameter *p);

// Whether a type names the parameter, or an associated type where none is given.
static bool mentions(Type type, const Parameter *p) {
    if (type.kind == TYPE_PARAM) {
        const Parameter *named = type_parameter(type);
        if (!p || !named->projection) {
            return p ? named == p : named->projection != NULL;
        }
        return mentions_any(projection_goal(named)->args, p);
    }
    for (size_t i = 0; i < part_count(type); ++i) {
        if (mentions(type_part(type, i), p)) {
            return true;
        }
    }
    return false;
}

static bool mentions_any(Generics args, const Parameter *p) {
    for (size_t i = 0; i < args.count; ++i) {
        if (mentions(args.args[i].type, p)) {
            return true;
        }
    }
    return false;
}

static bool contains_projection(Type type) {
    return mentions(type, NULL);
}

bool mentions_parameter(Type type, const Parameter *p) {
    assert(p);
    return mentions(type, p);
}

bool unresolved_projection(Type type) {
    return type.open && contains_projection(type);
}
