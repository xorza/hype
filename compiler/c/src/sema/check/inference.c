#include "inference.h"
#include "base/arena.h"
#include "base/intern.h"
#include "comptime.h"
#include "coverage.h"
#include "dispatch.h"
#include "expect.h"
#include "expr.h"
#include "number.h"
#include "operator.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/stated_types.h"
#include "sema/resolve/traits.h"
#include "sema/types/associated.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

struct Variable {
    Type assigned;
    Argument value;
    const Node *site;
    const char *name;
    Variable *next;
    // Of a header's parameter: whether it stands for no type without a size, and the last one that
    // was looked for in what it is assigned.
    bool sized;
    const Variable *seen_for;
};

// Arguments that stand together, of which a variable stands for one at least.
struct Inferred {
    Generics args;
    // What leaves them unstated.
    const Node *site;
    Inferred *next;
};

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
static Variable *new_variable(Checker *c, const Node *n, const char *name) {
    Variable *v = NEW(c->arena, Variable, 1);
    *v = (Variable){.site = n, .name = name, .next = c->body->variables};
    c->body->variables = v;
    return v;
}
Type number_variable(Checker *c, const Node *n, Type type) {
    type.open = true;
    type.data.variable = new_variable(c, n, NULL);
    return type;
}
static Argument open_parameter(Arena *arena, const Parameter *p, Variable *v) {
    if (p->node->kind == N_VALUE_PARAM) {
        Parameter *placeholder = NEW(arena, Parameter, 1);
        *placeholder =
            (Parameter){.name = "_", .node = p->node, .value_type = p->value_type, .inferred = v};
        return (Argument){.type = p->value_type, .symbol = placeholder};
    }
    return (Argument){.type = {.kind = INFER_TYPE, .name = "_", .open = true, .data.variable = v}};
}
bool infer_missing(Checker *c, const Node *n, Generics args) {
    if (!c->body) {
        return complete_arguments(c, n, args);
    }
    // Variables are pushed at the head. Report free arguments in declaration order.
    for (size_t i = args.count; i-- > 0;) {
        if (args.args[i].type.kind != UNKNOWN) {
            continue;
        }
        Parameter *p = args.params[i];
        if (p->node->kind == N_VALUE_PARAM && p->invalid_bound) {
            return false;
        }
        Variable *v = new_variable(c, n, p->name);
        args.args[i] = open_parameter(c->arena, p, v);
    }
    if (open_arguments(args)) {
        Inferred *together = NEW(c->arena, Inferred, 1);
        *together = (Inferred){.args = args, .site = n, .next = c->body->inferred};
        c->body->inferred = together;
    }
    return true;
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
    Generics left, right;
    // The types that were unified, or are being: one pair that does not fit ends it all.
    Interner *unified;
    Arena *arena;
} Headers;
typedef struct {
    Type left, right;
} TypePair;
static bool pair_has(const void *value, const void *key) {
    const TypePair *a = value, *b = key;
    return same_type(a->left, b->left) && same_type(a->right, b->right);
}
// Whether `left` and `right` are met for the first time.
static bool first_met(const Headers *headers, Type left, Type right) {
    const TypePair key = {.left = left, .right = right};
    const uint64_t hash = hashed(type_hash(left), type_hash(right));
    if (interned(headers->unified, hash, pair_has, &key)) {
        return false;
    }
    TypePair *met = NEW(headers->arena, TypePair, 1);
    *met = key;
    intern(headers->arena, headers->unified, hash, met);
    return true;
}
typedef struct {
    enum { COMPATIBLE, ASSIGN_TYPES, MATCH_WRITTEN } action;
    const Headers *headers;
    // Where the types that were settled are made, or NULL where none is.
    Arena *arena;
} Unification;

static const Argument *parameter_slot(const Headers *headers, const Parameter *p) {
    const Argument *slot = argument_for(headers->left, p);
    return slot ? slot : argument_for(headers->right, p);
}

static Argument value_of(Argument arg, const Headers *headers) {
    if (headers && arg.symbol) {
        const Argument *slot = parameter_slot(headers, arg.symbol);
        if (slot) {
            arg = *slot;
        }
    }
    return resolve_value(arg);
}
static bool same_value(Argument a, Argument b, Unification mode) {
    a = value_of(a, mode.headers);
    b = value_of(b, mode.headers);
    if (a.type.kind == UNKNOWN || b.type.kind == UNKNOWN ||
        (a.symbol == b.symbol && a.bits == b.bits)) {
        return true;
    }
    if (a.symbol && a.symbol->inferred) {
        if (mode.action == ASSIGN_TYPES) {
            a.symbol->inferred->value = b;
        }
        return true;
    }
    if (b.symbol && b.symbol->inferred) {
        if (mode.action == ASSIGN_TYPES) {
            b.symbol->inferred->value = a;
        }
        return true;
    }
    return false;
}
static Type root(Type type) {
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
    type = root(type);
    if (!type.open || type.kind == INFER_TYPE || unbound_number(type)) {
        return type;
    }
    return substitute(arena, (Generics){0}, type);
}
static Generics variable_arguments(Type type) {
    if (type.kind == TYPE_PARAM) {
        return projection_goal(parameter_if_any(type))->args;
    }
    return bound_if_any(type) ? object_bound(type)->args : named_record(type)->generics;
}
static Type type_of(Type type, const Headers *headers) {
    if (headers && type.kind == TYPE_PARAM) {
        const Argument *slot = parameter_slot(headers, type_parameter(type));
        if (slot) {
            type = slot->type;
        }
    }
    return root(type);
}

// Whether what stands so many types deep in one that is found is no part of a type, as none is as
// deep.
static bool too_deep(size_t depth) {
    return depth > TYPE_DEPTH_MAX;
}
static bool contains(Type type, const Variable *needle, size_t depth, const Headers *headers) {
    if (headers && too_deep(depth)) {
        return true;
    }
    // A variable of a header is assigned once, after one walk that looks for it: what it has been
    // through is not gone through again.
    while (headers && (type.kind == TYPE_PARAM || type.kind == INFER_TYPE)) {
        if (type.kind == TYPE_PARAM) {
            const Argument *slot = parameter_slot(headers, type_parameter(type));
            if (!slot) {
                break;
            }
            type = slot->type;
            continue;
        }
        Variable *v = type.data.variable;
        if (v == needle || v->seen_for == needle || !v->assigned.name) {
            return v == needle;
        }
        v->seen_for = needle;
        type = v->assigned;
    }
    type = type_of(type, headers);
    if (!type.open && !headers) {
        return false;
    }
    if (too_deep(depth)) {
        return true;
    }
    if (type.kind == INFER_TYPE || unbound_number(type)) {
        return type.data.variable == needle;
    }
    if (element_if_any(type)) {
        return contains(*element_of(type), needle, depth + 1, headers);
    }
    if (has_signature(type)) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; i++) {
            if (contains(f->params[i].type, needle, depth + 1, headers)) {
                return true;
            }
        }
        return contains(f->result, needle, depth + 1, headers);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; i++) {
            if (contains(named_record(type)->members[i].type, needle, depth + 1, headers)) {
                return true;
            }
        }
        return false;
    }
    if (!type.open && !record_if_any(type) && !bound_if_any(type)) {
        return false;
    }
    const Generics g = variable_arguments(type);
    for (size_t i = 0; i < g.count; i++) {
        if (contains(g.args[i].type, needle, depth + 1, headers)) {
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
    type = root(type);
    if (type.kind == UNKNOWN || too_deep(depth)) {
        return true;
    }
    if (type.kind == INFER_TYPE || unbound_number(type)) {
        return false;
    }
    if (element_if_any(type)) {
        return (type.kind == ARRAY_TYPE && failed_value(parameter_if_any(type))) ||
               holds_error(*element_of(type), depth + 1);
    }
    if (has_signature(type)) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; i++) {
            if (holds_error(f->params[i].type, depth + 1)) {
                return true;
            }
        }
        return holds_error(f->result, depth + 1);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; i++) {
            if (holds_error(named_record(type)->members[i].type, depth + 1)) {
                return true;
            }
        }
        return false;
    }
    if (!type.open && !record_if_any(type) && !bound_if_any(type)) {
        return false;
    }
    Generics args = variable_arguments(type);
    if (type.kind == DYN_TYPE) {
        // The first stands for the type that is hidden.
        ++args.args;
        --args.count;
    }
    return error_among(args, depth + 1);
}
static bool unify_arguments(Generics x, Generics y, size_t depth, Unification mode);
static bool unify(Type a, Type b, size_t depth, Unification mode) {
    if (too_deep(depth)) {
        return false;
    }
    a = type_of(a, mode.headers);
    b = type_of(b, mode.headers);
    if ((mode.action != MATCH_WRITTEN && (a.kind == UNKNOWN || b.kind == UNKNOWN)) ||
        same_type(a, b)) {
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
        if (contains(value, v, depth, mode.headers)) {
            return false;
        }
        v->assigned = value;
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
    if (mode.headers && !first_met(mode.headers, a, b)) {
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

static Generics open_header(Arena *arena, Generics params) {
    Generics g = fresh_arguments(arena, params);
    if (g.count) {
        Variable *variables = NEW(arena, Variable, g.count);
        for (size_t i = 0; i < g.count; ++i) {
            variables[i] = (Variable){.sized = !g.params[i]->unsized};
            g.args[i] = open_parameter(arena, g.params[i], &variables[i]);
        }
    }
    return g;
}

static bool valid_header(const Implementation *impl) {
    for (size_t i = 0; i < impl->generics.count; ++i) {
        const Parameter *p = impl->generics.params[i];
        if (p->node->kind == N_VALUE_PARAM && p->invalid_bound) {
            return false;
        }
    }
    return true;
}

Type open_impl_owner(Arena *arena, const Implementation *impl) {
    if (!valid_header(impl)) {
        return (Type){0};
    }
    return substitute(arena, open_header(arena, impl->generics), impl->header.args.args[0].type);
}

bool overlapping_headers(Arena *arena, const Implementation *a, const Implementation *b) {
    if (!valid_header(a) || !valid_header(b)) {
        return false;
    }
    // Both sides can bind a parameter, as in `Pair<T, u8>` and `Pair<i32, U>`.
    const ArenaMark mark = arena_mark(arena);
    Interner unified = {0};
    const Headers headers = {.left = open_header(arena, a->generics),
                             .right = open_header(arena, b->generics),
                             .unified = &unified,
                             .arena = arena};
    const Unification mode = {.action = ASSIGN_TYPES, .headers = &headers};
    const bool overlap = unify_arguments(a->header.args, b->header.args, 0, mode);
    arena_rewind(arena, mark);
    return overlap;
}
// An impl may spell out references that the trait puts into a `fn` through a type parameter.
bool written_alike(Type a, Type b) {
    return unify(a, b, 0, (Unification){.action = MATCH_WRITTEN});
}
bool could_be(Type expected, Type found) {
    return found.kind == NEVER || unify(expected, found, 0, (Unification){.action = COMPATIBLE});
}
bool equate(Arena *arena, Type left, Type right) {
    return unify(left, right, 0, (Unification){.action = ASSIGN_TYPES, .arena = arena});
}

// Tells that nothing states the type of the number that `v` stands for.
static void number_needed(Checker *c, const Variable *v) {
    diagnose(c->syntax, (Problem){.span = span_of(v->site),
                                  .text = "a number needs a type here: a suffix, as `5_i32`, "
                                          "or a place that states one"});
}
// The first number whose type `type` waits for, where it waits for nothing else.
static const Variable *number_missed(const Checker *c, Type type) {
    const Variable *first = NULL;
    for (const Variable *v = c->body->variables; v; v = v->next) {
        if (!v->assigned.name && contains(type, v, 0, NULL)) {
            if (v->name) {
                return NULL;
            }
            first = v;
        }
    }
    return first;
}
void type_needed(Checker *c, Type type, const Node *at) {
    const Variable *number = number_missed(c, type);
    if (number) {
        number_needed(c, number);
    } else {
        check_error(c, at, "nothing before this states its type: write it where the value is made");
    }
    // It waits for the arguments of an associated type, which are told of by this.
    type = root(type);
    if (type.kind == TYPE_PARAM) {
        abandon_arguments(variable_arguments(type));
    } else {
        abandon_inference(type);
    }
}

// A name whose type nothing before its first use states.
typedef struct OpenName OpenName;
struct OpenName {
    const Binding *binding;
    OpenName *next;
};
static void push_name(Checker *c, OpenName **names, const Binding *b) {
    OpenName *name = NEW(c->arena, OpenName, 1);
    *name = (OpenName){.binding = b, .next = *names};
    *names = name;
}
static bool open_variable(const Variable *v) {
    return !v->assigned.name && v->value.type.kind == UNKNOWN;
}
// Whether each type that `type` waits for is one that a name noted before waits for.
static bool is_noted(const Checker *c, Type type) {
    bool noted = false;
    for (const Variable *own = c->body->variables; own; own = own->next) {
        if (!open_variable(own) || !contains(type, own, 0, NULL)) {
            continue;
        }
        const OpenName *it = c->body->open_names;
        while (it && !contains(it->binding->type, own, 0, NULL)) {
            it = it->next;
        }
        noted = it != NULL;
        if (!noted) {
            return false;
        }
    }
    return noted;
}
void note_open(Checker *c, const Binding *b) {
    const Type type = resolve_type(c->arena, b->type);
    if (!type.open || is_noted(c, type)) {
        return;
    }
    push_name(c, &c->body->open_names, b);
}
void add_open_param(Checker *c, const Binding *b) {
    push_name(c, &c->body->open_params, b);
}
void need_known(Checker *c, Type type, const Node *at) {
    type = resolve_type(c->arena, type);
    // A number is copied, whichever it is.
    if (type.open && !number_missed(c, type) && !c->body->open_names) {
        type_needed(c, type, at);
    }
}
// Tells of each name of the body whose type only what follows its declaration states. One that
// nothing does is told of where it is made.
static void tell_open_names(Checker *c) {
    OpenName *first = NULL;
    for (OpenName *it = c->body->open_names, *next = NULL; it; it = next) {
        next = it->next;
        it->next = first;
        first = it;
    }
    c->body->open_names = NULL;
    for (const OpenName *it = first; it; it = it->next) {
        const Type type = resolve_type(c->arena, it->binding->type);
        if (!type.open && !holds_error(type, 0)) {
            const char *follows =
                combine(c->arena, "` is not known here, and what follows makes it `", type.name,
                        "`: state it");
            diagnose(c->syntax, (Problem){.span = it->binding->at->span,
                                          .text = combine(c->arena, "the type of `",
                                                          it->binding->name, follows)});
            it->binding->function->invalid = true;
        }
    }
}

bool known_for(Checker *c, Type type, Lang trait, const Node *at) {
    type = resolve_type(c->arena, type);
    if (type.kind != INFER_TYPE && (type.kind != TYPE_PARAM || !type.open)) {
        return true;
    }
    if (trait != LI_NONE && type.kind == TYPE_PARAM) {
        for (const Bound *b = bounds_of(c, type); b; b = b->next) {
            if (b->trait->lang == trait) {
                return true;
            }
        }
    }
    type_needed(c, type, at);
    return false;
}

static bool mentions_any(Generics args, size_t first, const Parameter *p);
// Whether a type names the parameter, or an associated type where none is given.
static bool mentions(Type type, const Parameter *p) {
    if (type.kind == TYPE_PARAM) {
        const Parameter *named = type_parameter(type);
        if (!p || !named->projection) {
            return p ? named == p : named->projection != NULL;
        }
        return mentions_any(projection_goal(named)->args, 0, p);
    }
    if (element_if_any(type)) {
        return mentions(*element_of(type), p);
    }
    if (has_signature(type)) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; ++i) {
            if (mentions(f->params[i].type, p)) {
                return true;
            }
        }
        return mentions(f->result, p);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; ++i) {
            if (mentions(named_record(type)->members[i].type, p)) {
                return true;
            }
        }
        return false;
    }
    if (record_if_any(type)) {
        return mentions_any(named_record(type)->generics, 0, p);
    }
    return bound_if_any(type) && mentions_any(object_bound(type)->args, 1, p);
}
static bool mentions_any(Generics args, size_t first, const Parameter *p) {
    for (size_t i = first; i < args.count; ++i) {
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

// An associated type does not determine the arguments of its owner. Its
// bounds hold now, but a later line may select the impl and therefore its type.
typedef struct Obligation Obligation;
struct Obligation {
    // What it stands in: the body, or a closure in it.
    Function *user;
    const Node *node;
    Type want;
    union {
        Type found;
        Expr *value;
        const Bound *goal;
    } input;
    // A type that a bound states is told of by the bound where it is another.
    enum { TYPE_EQUALITY, STATED_TYPE, VALUE_USE, REQUIREMENT } kind;
    LateUse use;
    // Of types that wait for each other, where one is wrong.
    bool abandoned;
    Obligation *next;
};

static void remember(Checker *c, Obligation value) {
    Obligation *pending = NEW(c->arena, Obligation, 1);
    value.user = c->function;
    value.next = c->body->obligations;
    *pending = value;
    c->body->obligations = pending;
}

void delay_use(Checker *c, LateUse use, Expr *value, Type want) {
    remember(c, (Obligation){.kind = VALUE_USE,
                             .node = value->node,
                             .input.value = value,
                             .want = want,
                             .use = use});
}
void delay_requirement(Checker *c, const Node *n, const Bound *goal) {
    remember(c,
             (Obligation){.kind = REQUIREMENT, .node = n, .input.goal = goal, .want = unit_type()});
}
void delay_type(Checker *c, const Node *n, Type want, Type found) {
    remember(c, (Obligation){.kind = TYPE_EQUALITY, .node = n, .input.found = found, .want = want});
}

// Infers from what the bound `b` of a parameter of `g`, `need` with its arguments put in, states at
// `nth`.
static void infer_from(Checker *c, const Node *n, Generics g, const Bound *b, const Bound *need,
                       size_t nth, bool is_whole) {
    const Parameter *item = b->stated.params[nth];
    const Bound *s = next_giving(b->trait->generics.params[0]->bounds, item);
    for (; s; s = next_giving(s->next, item)) {
        const Type found = associated_of(c->arena, need, s, item);
        infer(g, b->stated.args[nth].type, found);
        const Type stated = substitute(c->arena, g, b->stated.args[nth].type);
        if (stated.kind == INFER_TYPE && found.kind == UNKNOWN) {
            const Generics of = substitute_arguments(c->arena, (Generics){0}, need->args);
            if (!open_arguments(of) && !error_among(of, 0)) {
                // Nothing meets the bound, or what the impl gives is wrong, which is told there.
                abandon_inference(stated);
            }
        }
        if (stated.kind == UNKNOWN || found.kind == UNKNOWN) {
            continue;
        }
        (void)equate(c->arena, stated, found);
        if (is_whole && unresolved_projection(found)) {
            remember(c, (Obligation){
                            .kind = STATED_TYPE, .node = n, .input.found = found, .want = stated});
        }
    }
}
void infer_stated(Checker *c, const Node *n, Generics g, bool is_whole) {
    for (size_t i = 0; i < g.count; ++i) {
        for (const Bound *b = g.params[i]->bounds; b; b = b->next) {
            if (!b->stated.count || g.args[i].type.kind == UNKNOWN) {
                continue;
            }
            Bound need = *b;
            need.args = substitute_arguments(c->arena, g, b->args);
            if (!inferred(need.args)) {
                continue;
            }
            for (size_t j = 0; j < b->stated.count; ++j) {
                infer_from(c, n, g, b, &need, j, is_whole);
            }
        }
    }
}

// Whether an impl of `trait` on what `type` is, whatever its arguments, lacks one of the associated
// types that `stated` names or gives a wrong one, which is told there.
static bool gives_wrong(const Trait *trait, Type type, Generics stated) {
    if (!record_if_any(type)) {
        return false;
    }
    for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
        const Type on = impl->header.args.args[0].type;
        if (!record_if_any(on) || named_record(on)->item != named_record(type)->item) {
            continue;
        }
        for (size_t i = 0; i < stated.count; ++i) {
            if (type_given(impl, stated.params[i]->name).kind == UNKNOWN) {
                return true;
            }
        }
    }
    return false;
}
// Leaves untold what a bound of `g` alone would state, by an associated type of an argument that is
// open itself or gives none: that one is told of. What is wrong with the one of the impl is told,
// and may have stated the argument too.
static void abandon_stated(Checker *c, Generics g) {
    for (size_t i = 0; i < g.count; ++i) {
        for (const Bound *b = g.params[i]->bounds; b; b = b->next) {
            Bound need = *b;
            need.args = substitute_arguments(c->arena, g, b->args);
            if (gives_wrong(b->trait, resolve_type(c->arena, need.args.args[0].type), b->stated)) {
                abandon_arguments(need.args);
            }
            for (size_t j = 0; j < b->stated.count; ++j) {
                const Parameter *item = b->stated.params[j];
                const Bound *s = next_giving(b->trait->generics.params[0]->bounds, item);
                for (; s; s = next_giving(s->next, item)) {
                    const Type found = associated_of(c->arena, &need, s, item);
                    const Type stated = substitute(c->arena, g, b->stated.args[j].type);
                    if (found.kind == UNKNOWN && stated.kind == INFER_TYPE) {
                        abandon_inference(stated);
                    }
                }
            }
        }
    }
}

static void apply_use(Checker *c, const Obligation *pending, Type want) {
    Expr *slot = pending->input.value;
    slot->type = resolve_type(c->arena, slot->type);
    if (slot->type.open || slot->type.kind == UNKNOWN) {
        return;
    }
    if (pending->use == NEGATE_VALUE) {
        if (slot->type.kind == UNSIGNED) {
            wrong_operand(c, pending->node, slot->type);
        }
        return;
    }
    Expr *input = NEW(c->arena, Expr, 1);
    *input = *slot;
    input->next = NULL;
    input->label = NULL;
    Expr *result = given(c, input, want, RETURNED);
    result->next = slot->next;
    result->label = slot->label;
    *slot = *result;
}

// The one a body met last is first until its end.
static void order_obligations(BodyCheck *body) {
    Obligation *first = NULL;
    while (body->obligations) {
        Obligation *p = body->obligations;
        body->obligations = p->next;
        p->next = first;
        first = p;
    }
    body->obligations = first;
}
static size_t count_open(const BodyCheck *body) {
    size_t count = 0;
    for (const Variable *v = body->variables; v; v = v->next) {
        count += open_variable(v);
    }
    return count;
}
static void settle_equalities(Checker *c) {
    Checker user = *c;
    for (Obligation **at = &c->body->obligations; *at;) {
        const Obligation *p = *at;
        user.function = p->user;
        if (p->kind == TYPE_EQUALITY || p->kind == STATED_TYPE) {
            const Type want = resolve_type(c->arena, p->want);
            const Type actual = resolve_type(c->arena, p->input.found);
            if (!unresolved_projection(want) && !unresolved_projection(actual)) {
                if (p->kind == TYPE_EQUALITY) {
                    require_type(&user, p->node, want, actual);
                } else {
                    (void)equate(c->arena, want, actual);
                }
                *at = p->next;
                continue;
            }
            (void)equate(c->arena, want, actual);
        }
        at = &(*at)->next;
    }
}
// What one equality binds may select the impl that another waits for, so all are asked again
// until a round binds nothing.
static void settle_types(Checker *c) {
    order_obligations(c->body);
    size_t before = 0, open = count_open(c->body);
    do {
        settle_equalities(c);
        before = open;
        open = count_open(c->body);
    } while (open < before);
}
static void meet(Checker *c, const Obligation *p) {
    if (p->kind == REQUIREMENT) {
        Bound goal = *p->input.goal;
        goal.args = substitute_arguments(c->arena, (Generics){0}, goal.args);
        (void)check_requirement(c, p->node, &goal);
        return;
    }
    const Type want = resolve_type(c->arena, p->want);
    if (want.open) {
        return;
    }
    if (p->kind == TYPE_EQUALITY) {
        const Type actual = resolve_type(c->arena, p->input.found);
        if (!actual.open) {
            require_type(c, p->node, want, actual);
        }
    } else if (p->kind == VALUE_USE) {
        apply_use(c, p, want);
    }
}
static void meet_obligations(Checker *c) {
    const Obligation *first = c->body->obligations;
    c->body->obligations = NULL;
    Checker user = *c;
    for (const Obligation *p = first; p; p = p->next) {
        const size_t before = c->syntax->error_count;
        user.function = p->user;
        meet(&user, p);
        if (before != c->syntax->error_count) {
            p->user->invalid = true;
        }
    }
}

static void settle_expr(Checker *c, Expr *expr) {
    const bool pending = expr->kind == ERASE && (expr->type.open || expr->first->type.open);
    const bool number = expr->kind == LITERAL && unbound_number(expr->type);
    const bool inferred_fields = expr->type.open && (expr->kind == STRUCT || expr->kind == VARIANT);
    const Type inferred = root(expr->type);
    Type type = resolve_type(c->arena, expr->type);
    expr->type = type;
    if (number && type.kind != UNKNOWN) {
        finish_number(c, expr);
    }
    if (inferred_fields && record_if_any(type) && named_record(type)->item) {
        (void)accepts_arguments(c, expr->node, type);
    } else if (inferred_fields && type.kind == UNKNOWN && record_if_any(inferred)) {
        const Generics args =
            substitute_arguments(c->arena, (Generics){0}, named_record(inferred)->generics);
        if (!wrong_argument(args)) {
            (void)require_bounds(c, expr->node, args);
        }
    }
    if (expr->kind == CALL && expr->value.callee) {
        Function *callee = expr->value.callee;
        if (callee->origin && open_arguments(callee->generics)) {
            Generics args = substitute_arguments(c->arena, (Generics){0}, callee->generics);
            (void)check_bounds(c, expr->node, callee->origin, args);
            callee = function_instance(c->arena, callee->origin, args);
            expr->value.callee = callee;
            expr->type = callee->result;
            if (callee->trait) {
                (void)resolve_method(c->arena, callee);
            }
        }
    } else if (expr->kind == GLOBAL && expr->named && expr->named->function->origin &&
               open_arguments(expr->named->function->generics)) {
        Function *f = expr->named->function;
        Generics args = substitute_arguments(c->arena, (Generics){0}, f->generics);
        Expr *value = constant_instance(c, expr->node, f->origin, args);
        expr->kind = value->kind;
        expr->named = value->named;
        expr->type = value->type;
        expr->value = value->value;
    } else if (expr->kind == LET || expr->kind == BINDING || expr->kind == BOUND) {
        Binding *b = expr->value.binding;
        if (b) {
            b->type = resolve_type(c->arena, b->type);
        }
    } else if (expr->kind == VARIANT && record_if_any(type) && expr->value.variant) {
        expr->value.variant = &record_of(type)->variants[expr->value.variant->index];
    }
    // What is wrong is told of elsewhere, as of an `impl` that lacks an associated type.
    if (expr->type.kind == UNKNOWN) {
        c->function->invalid = true;
    }
    for (Expr *item = expr->first; item; item = item->next) {
        settle_expr(c, item);
        if (item->label && record_if_any(type) && item->label->index < record_of(type)->count) {
            item->label = &record_of(type)->members[item->label->index];
        }
    }
    if (pending) {
        const bool lent = reference(type) && reference(expr->first->type);
        const Type object = lent ? *element_of(type) : boxed_type(type);
        const Type owner = lent ? *element_of(expr->first->type) : boxed_type(expr->first->type);
        if (object.kind == DYN_TYPE && owner.kind != UNKNOWN &&
            !check_erasure(c, expr->node, object, owner)) {
            c->function->invalid = true;
        }
    }
    if (expr->kind == PROJECT && expr->first && record_if_any(expr->first->type) &&
        expr->value.member) {
        expr->value.member = &record_of(expr->first->type)->members[expr->value.member->index];
    }
    if (expr->kind == CALL_FN && expr->first) {
        Type base = expr->first->type;
        if (reference(base)) {
            base = *element_of(base);
        }
        if (has_signature(base)) {
            expr->value.callee = signature_of(base);
        }
    }
}
static void abandon_value(const Parameter *p) {
    if (p && p->inferred) {
        const Argument arg = resolve_value((Argument){.symbol = p});
        if (arg.symbol && arg.symbol->inferred) {
            arg.symbol->inferred->assigned = unknown_type();
        }
    }
}
static void abandon(Type type, size_t depth) {
    type = root(type);
    // What is wrong states no argument of an associated type.
    if (!type.open || type.kind == TYPE_PARAM) {
        return;
    }
    if (unbound_number(type) || type.kind == INFER_TYPE) {
        type.data.variable->assigned = unknown_type();
        return;
    }
    if (too_deep(depth)) {
        return;
    }
    if (element_if_any(type)) {
        if (type.kind == ARRAY_TYPE) {
            abandon_value(parameter_if_any(type));
        }
        abandon(*element_of(type), depth + 1);
    } else if (has_signature(type)) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; ++i) {
            abandon(f->params[i].type, depth + 1);
        }
        abandon(f->result, depth + 1);
    } else if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; ++i) {
            abandon(named_record(type)->members[i].type, depth + 1);
        }
    } else {
        const Generics g = variable_arguments(type);
        for (size_t i = 0; i < g.count; ++i) {
            abandon(g.args[i].type, depth + 1);
            abandon_value(g.args[i].symbol);
        }
    }
}
void abandon_arguments(Generics args) {
    for (size_t i = 0; i < args.count; ++i) {
        abandon(args.args[i].type, 0);
        abandon_value(args.args[i].symbol);
    }
}
void abandon_inference(Type type) {
    abandon(type, 0);
}
void take_branch(Checker *c, BranchType *of, const Expr *value) {
    if (value->type.kind == NEVER) {
        return;
    }
    Type type = value->type;
    if (of->type.kind == UNKNOWN) {
        abandon_inference(type);
        type = resolve_type(c->arena, type);
    }
    if (of->type.kind == NEVER || of->type.kind == UNKNOWN) {
        of->type = type;
    }
    // Beside a wrong type stated for them, that may be why the branches differ.
    if (of->want.kind == UNKNOWN && !c->invalid_hint) {
        of->want = of->type;
    }
}
// Whether `type` waits for an argument, or did and is wrong.
static bool unknown_yet(Checker *c, Type type) {
    return unresolved_projection(resolve_type(c->arena, type)) || holds_error(type, 0);
}
// Whether the number that `v` stands for is compared with what waits for a type itself: what states
// the one states the other.
static bool waits_for_other(Checker *c, const Variable *v) {
    for (const Obligation *p = c->body->obligations; p; p = p->next) {
        if ((p->kind == TYPE_EQUALITY || p->kind == STATED_TYPE) &&
            ((contains(p->want, v, 0, NULL) && unknown_yet(c, p->input.found)) ||
             (contains(p->input.found, v, 0, NULL) && unknown_yet(c, p->want)))) {
            return true;
        }
    }
    return false;
}
// Leaves untold what waits for a type that is wrong by now.
static void abandon_waiting(Checker *c) {
    // Each round but the last abandons one more.
    for (bool changed = true; changed;) {
        changed = false;
        for (Obligation *p = c->body->obligations; p; p = p->next) {
            if (p->abandoned || (p->kind != TYPE_EQUALITY && p->kind != STATED_TYPE) ||
                (!holds_error(p->want, 0) && !holds_error(p->input.found, 0))) {
                continue;
            }
            abandon_inference(p->want);
            abandon_inference(p->input.found);
            p->abandoned = true;
            changed = true;
        }
    }
}
static void settle_numbers(Checker *c, const Variable *mark) {
    // A number that waits for another is told of where that one is not alone.
    for (int round = 0; round < 2; ++round) {
        bool told = false;
        for (Variable *v = c->body->variables; v != mark; v = v->next) {
            if (!v->name && !v->assigned.name && (round || !waits_for_other(c, v))) {
                number_needed(c, v);
                v->assigned = unknown_type();
                c->function->invalid = true;
                told = true;
            }
        }
        if (told) {
            abandon_waiting(c);
        }
    }
}
Marks marks_of(const Checker *c) {
    return (Marks){.variables = c->body->variables, .params = c->body->open_params};
}
// Notes each parameter added since `mark` that has no type yet.
static void note_params(Checker *c, const OpenName *mark) {
    OpenName *first = NULL;
    for (OpenName *it = c->body->open_params, *next = NULL; it != mark; it = next) {
        next = it->next;
        it->next = first;
        first = it;
        c->body->open_params = next;
    }
    for (const OpenName *it = first; it; it = it->next) {
        note_open(c, it->binding);
    }
}
void settle_statement(Checker *c, Marks marks) {
    settle_numbers(c, marks.variables);
    note_params(c, marks.params);
}
void cannot_infer(Checker *c, const Node *site, const char *name) {
    diagnose(c->syntax, (Problem){.span = span_of(site),
                                  .text = combine(c->arena, "nothing here states the argument of `",
                                                  name, "`: a call states it in `< >`")});
}
// Whether `type` holds a closure, `within` a `fn` type or in one that it holds itself.
static bool holds_closure(Type type, bool within) {
    if (is_closure(type)) {
        return within;
    }
    if (element_if_any(type)) {
        return holds_closure(*element_of(type), within);
    }
    if (has_signature(type)) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; ++i) {
            if (holds_closure(f->params[i].type, true)) {
                return true;
            }
        }
        return holds_closure(f->result, true);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; ++i) {
            if (holds_closure(named_record(type)->members[i].type, within)) {
                return true;
            }
        }
        return false;
    }
    if (!record_if_any(type) && !bound_if_any(type)) {
        return false;
    }
    const Generics g = variable_arguments(type);
    // The first of a `dyn` stands for the type that is hidden.
    for (size_t i = type.kind == DYN_TYPE; i < g.count; ++i) {
        if (holds_closure(g.args[i].type, within)) {
            return true;
        }
    }
    return false;
}
// Whether `expr` gives a function named there as a `fn` that it is told not to fit.
static bool names_misfit(const Expr *expr) {
    while (expr->first && (expr->kind == ERASE || expr->kind == OWN || expr->kind == BORROW)) {
        expr = expr->first;
    }
    return is_closure(expr->type) && named_record(expr->type)->closure->told_wrong;
}
// The first of `expr` and what it is made of, as they are evaluated, whose type holds a `fn` that
// takes or gives a closure.
static const Expr *fn_of_closure(const Expr *expr) {
    if (expr->kind == CLOSURE && is_closure(expr->type)) {
        const Expr *found = fn_of_closure(named_record(expr->type)->closure->body);
        if (found) {
            return found;
        }
    }
    for (const Expr *item = expr->first; item; item = item->next) {
        const Expr *found = fn_of_closure(item);
        if (found) {
            return found;
        }
    }
    return holds_closure(expr->type, false) && !names_misfit(expr) ? expr : NULL;
}
static void refuse_fn_of_closure(Checker *c) {
    Function *root_fn = c->function;
    if (!root_fn->first_closure) {
        return;
    }
    const Expr *of_body = fn_of_closure(root_fn->body);
    const Node *found = of_body ? of_body->node : NULL;
    for (const Function *f = root_fn->first_closure; f && !found; f = f->next_closure) {
        if (!f->told_wrong && holds_closure(resolve_type(c->arena, f->result), true)) {
            found = f->node;
        }
    }
    if (found) {
        check_error(c, found,
                    "a `fn` takes no closure and gives none, as each is of a type of its own: a "
                    "`Box<fn>` holds any");
        root_fn->invalid = true;
    }
}
bool settle_body(Checker *c) {
    Function *root_fn = c->function;
    if (!c->body->variables) {
        refuse_fn_of_closure(c);
        return check_coverage(c);
    }
    // What the body's value holds is the last statement there is.
    note_params(c, NULL);
    settle_types(c);
    settle_numbers(c, NULL);
    // One beside an error is not told of: what is wrong there may have stated it. All are asked
    // before any is told of, so the order they stand in says nothing.
    Inferred *wrong = NULL, *open = NULL;
    for (Inferred *it = c->body->inferred, *next = NULL; it; it = next) {
        next = it->next;
        Inferred **list = error_among(it->args, 0) ? &wrong : &open;
        it->next = *list;
        *list = it;
    }
    for (const Inferred *it = wrong; it; it = it->next) {
        abandon_arguments(it->args);
        abandon_stated(c, it->args);
    }
    for (const Inferred *it = open; it; it = it->next) {
        abandon_stated(c, it->args);
    }
    // Of several that are one, the first is told of.
    for (const Inferred *it = open; it; it = it->next) {
        for (size_t i = 0; i < it->args.count; ++i) {
            const Argument arg = resolve_value(it->args.args[i]);
            const Type type = resolve_type(c->arena, arg.type);
            Variable *v = arg.symbol                ? arg.symbol->inferred
                          : type.kind == INFER_TYPE ? type.data.variable
                                                    : NULL;
            if (v && open_variable(v)) {
                cannot_infer(c, it->site, it->args.params[i]->name);
                v->assigned = unknown_type();
            }
        }
    }
    tell_open_names(c);
    settle_expr(c, root_fn->body);
    for (Function *f = root_fn->first_closure; f; f = f->next_closure) {
        f->result = resolve_type(c->arena, f->result);
        for (size_t i = 0; i < f->arity; i++) {
            f->params[i].type = resolve_type(c->arena, f->params[i].type);
        }
        const Type env = f->params[0].type;
        Record *r = named_record(without_reference(env))->item->value.record;
        for (size_t i = 0; i < r->count; i++) {
            r->members[i].type = resolve_type(c->arena, r->members[i].type);
        }
        (void)layout_fields(r);
        f->callable = resolve_type(c->arena, f->callable);
        const size_t before = c->syntax->error_count;
        settle_expr(c, f->body);
        if (before != c->syntax->error_count) {
            f->invalid = true;
        }
    }
    meet_obligations(c);
    refuse_fn_of_closure(c);
    return check_coverage(c);
}
