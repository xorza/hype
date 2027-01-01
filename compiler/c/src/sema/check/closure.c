#include "closure.h"
#include "array.h"
#include "base/arena.h"
#include "call.h"
#include "effects.h"
#include "embed.h"
#include "expect.h"
#include "expr.h"
#include "fallible.h"
#include "inference.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/constant.h"
#include "sema/resolve/dynamic.h"
#include "sema/resolve/effects.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/marker.h"
#include "sema/resolve/names.h"
#include "sema/resolve/on_demand.h"
#include "sema/resolve/requirements.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/type_read.h"
#include "sema/resolve/variables.h"
#include "sema/types/callable.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/regions.h"
#include "sema/types/solve.h"
#include "sema/types/stated.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "sema/types/variance.h"
#include "shader_value.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

typedef enum { READ_CAPTURE, CHANGE_CAPTURE, MOVE_CAPTURE } AccessMode;
typedef struct Capture Capture;
struct Capture {
    const Expr *use;
    // What is read, changed or moved, which starts at `use`: or the name of a pattern that changes
    // it.
    const Expr *place;
    const char *name;
    AccessMode access;
    Capture *next;
};
typedef struct {
    Arena *arena;
    Function *function;
    Capture *first;
    size_t count;
} Captures;

// The first name of a pattern that is a `&mut` to a part of what is matched. One that is told of
// lends nothing.
static const Expr *lent_mut(Arena *arena, const Expr *pattern) {
    const Type matched = resolve_type(arena, pattern->type);
    if (matched.kind == UNKNOWN) {
        return NULL;
    }
    if (pattern->kind == BOUND) {
        const Type held = resolve_type(arena, pattern->value.binding->type);
        return held.kind == MUT_REF && !same_type(held, matched) ? pattern : NULL;
    }
    for (const Expr *part = pattern->first; part; part = part->next) {
        const Expr *name = lent_mut(arena, part);
        if (name) {
            return name;
        }
    }
    return NULL;
}
static void collect(Captures *captures, const Expr *e, AccessMode access, const Expr *place);
// Whether the part of a `match`, an `is` or a `let` holds patterns, and is not a value they match.
static bool holds_patterns(const Expr *e, const Expr *part) {
    return e->kind == MATCH ? part->kind == ARM : part == e->first;
}
// The pattern of a part for the value at a position, where the arm has one for it.
static const Expr *pattern_at(const Expr *part, size_t position) {
    if (part->kind != ARM) {
        return part;
    }
    const Expr *found = part->first;
    for (size_t i = 0; found && i < position; ++i) {
        found = found->next;
    }
    // What follows the patterns is the guard, and the value last.
    return found && found->next && found != part->value.arm->guard ? found : NULL;
}
// Of one of these: a name of a pattern may change the value that it takes apart.
static void collect_matched(Captures *captures, const Expr *e) {
    const Expr *value = e->first;
    while (value && holds_patterns(e, value)) {
        value = value->next;
    }
    for (size_t nth = 0; value; value = value->next, ++nth) {
        if (e->kind == UNPACK && nth == 1) {
            // What the `else` of a `let` runs is matched by nothing.
            collect(captures, value, READ_CAPTURE, value);
            break;
        }
        const Expr *name = NULL;
        for (const Expr *part = e->first; !name && holds_patterns(e, part); part = part->next) {
            const Expr *pattern = pattern_at(part, nth);
            name = pattern ? lent_mut(captures->arena, pattern) : NULL;
        }
        collect(captures, value, name ? CHANGE_CAPTURE : READ_CAPTURE, name ? name : value);
    }
    for (const Expr *part = e->first; part && holds_patterns(e, part); part = part->next) {
        collect(captures, part, READ_CAPTURE, part);
    }
}
// Whether a borrow is a `&mut`, which one of a wrong type is by what is written.
static bool lends_mut(const Expr *e) {
    return e->type.kind == MUT_REF || (e->type.kind == UNKNOWN && e->node->kind == N_UNARY &&
                                       tag_of(e->node, R_OP) == V_REF_MUT);
}
static void collect(Captures *captures, const Expr *e, AccessMode access, const Expr *place) {
    if (e->kind == BINDING && e->value.binding->function != captures->function) {
        for (Capture *it = captures->first; it; it = it->next) {
            if (it->use->value.binding == e->value.binding) {
                if (access > it->access) {
                    it->access = access;
                    it->use = e;
                    it->place = place;
                }
                return;
            }
        }
        const Binding *bound = e->value.binding;
        const Trait *effect = bound->effect;
        const char *name = effect ? qualified_name(captures->arena, effect->checked,
                                                   effect->item->module, effect->item->name)
                                  : bound->name;
        Capture **slot = &captures->first;
        while (*slot && strcmp((*slot)->name, name) < 0) {
            slot = &(*slot)->next;
        }
        Capture *added = NEW(captures->arena, Capture, 1);
        *added = (Capture){.use = e, .place = place, .name = name, .access = access, .next = *slot};
        *slot = added;
        ++captures->count;
        return;
    }
    if (e->kind == MATCH || e->kind == IS || e->kind == UNPACK) {
        collect_matched(captures, e);
        return;
    }
    // What a pointer leads to changes, and the pointer is read. So is a `&`, through which nothing
    // changes, which is told, and what has no such field, which is no place that changes.
    const bool read =
        (e->kind == DEREF && (pointer(e->first->type) || e->first->type.kind == UNKNOWN ||
                              (e->first->type.kind == SHARED_REF && access == CHANGE_CAPTURE))) ||
        (e->kind == PROJECT && !e->value.member);
    AccessMode first = READ_CAPTURE;
    if (!read && (e->kind == PROJECT || e->kind == INDEX || e->kind == SLICE || e->kind == DEREF)) {
        first = access;
    } else if ((e->kind == BORROW && lends_mut(e)) ||
               (e->kind == BINARY && e->value.op >= V_ASSIGN)) {
        first = CHANGE_CAPTURE;
    } else if (e->kind == TAKE) {
        first = MOVE_CAPTURE;
    }
    const bool is_part = first == access && (e->kind == PROJECT || e->kind == INDEX ||
                                             e->kind == SLICE || e->kind == DEREF);
    for (const Expr *item = e->first; item; item = item->next) {
        collect(captures, item, first, is_part && item == e->first ? place : item);
        first = READ_CAPTURE;
    }
}
static Expr *binding(Checker *c, const Node *at, Binding *b) {
    Expr *e = make_expr(c, at, BINDING, b->type, NULL);
    e->value.binding = b;
    return e;
}
static const char *closure_name(Arena *arena, Function *parent) {
    Buffer name = {.arena = arena};
    write_string(&name, parent->qualified);
    write_string(&name, ".{closure#");
    decimal(&name, parent->closure_count);
    write_string(&name, "}");
    repeat(&name, 0, 1);
    return name.data;
}
bool by_value(const Function *f) {
    return f->node->kind == N_CLOSURE && tag_of(f->node, R_CAPTURE) == V_BY_VALUE;
}

static void moved_capture(Checker *c, const Node *at, const Binding *b) {
    check_error(c, at,
                COMBINE(c->arena, "the closure captures `", b->name,
                        "` by reference, and nothing is moved out of one: `move` captures it by "
                        "value"));
}

static void moved_once(Checker *c, const Node *at, const Binding *b) {
    check_error(
        c, at,
        COMBINE(c->arena, "the closure moves `", b->name,
                "` out, so it is called once: it is taken as `fn`, not `&fn` or `&mut fn`"));
}
bool owns_captured(const Function *f) {
    return by_value(f) && !f->called_again;
}
void cannot_give(Checker *c, const Node *at, const Binding *b) {
    assert(!owns_captured(c->function));
    if (by_value(c->function)) {
        moved_once(c, at, b);
    } else {
        moved_capture(c, at, b);
    }
}

static Expr *capture_value(Checker *c, Expr *value) {
    const Node *at = value->node;
    Arena *arena = c->arena;
    if (resolve_type(arena, value->type).open) {
        need_known(c, value->type, at);
        return value;
    }
    if (must_close(value->type)) {
        check_error(c, at,
                    COMBINE(arena, "`", value->type.name,
                            "` is must-close, and a closure that takes it may never be called: it "
                            "is lent to the closure, or given as an argument of its call"));
    }
    const PlaceReach reach = reach_of(c, value);
    if (!copyable(value->type) && !(reach.kind == GUARDED && cannot_take(c, value, reach))) {
        value = make_expr(c, at, TAKE, value->type, value);
    }
    return value;
}

static Expr *environment(Checker *c, Function *f, Type want, Expr *owned) {
    Function *parent = f->enclosing;
    Arena *arena = c->arena;
    const Node *n = f->node;
    Captures captures = {.arena = arena, .function = f};
    collect(&captures, f->body, READ_CAPTURE, f->body);
    for (const Expr *held = f->held; held; held = held->next) {
        collect(&captures, held, READ_CAPTURE, held);
    }
    f->qualified = closure_name(arena, parent);
    // Nothing names one that is wrong, so the next one has its number.
    parent->closure_count += f->told_wrong ? 0 : 1;
    // A constant is computed for each instance of the function it stands in.
    if (function_around(parent)->origin) {
        f->generics = (Generics){0};
    }
    Item *item = NEW(arena, Item, 1);
    Record *r = NEW(arena, Record, 1);
    *item = (Item){
        .name = f->qualified, .node = n, .module = f->module, .value.record = r, .at = n->first};
    *r = (Record){.item = item,
                  .name = instance_name(arena, f->qualified, f->generics),
                  .members = NEW(arena, Member, captures.count),
                  .generics = f->generics,
                  .closure = f,
                  .count = captures.count,
                  .state = COMPLETE};
    Type type = {.kind = STRUCT_TYPE,
                 .data.record = r,
                 .name = r->name,
                 .nested = argument_types(r->generics)};
    Expr *closure = make_expr(c, n, CLOSURE, type, NULL);
    Expr **tail = &closure->first;
    const bool move_all = owned || by_value(f);
    TypeKind passing = without_reference(want).kind == FUNCTION_TYPE ? want.kind : SHARED_REF;
    size_t i = 0;
    for (Capture *it = captures.first; it; it = it->next, i++) {
        Binding *b = it->use->value.binding;
        const Node *at = it->access == CHANGE_CAPTURE ? it->place->node : it->use->node;
        // An effect lends the implementation itself. Borrowing that reference
        // again would tie the closure to the storage of the hidden argument.
        const bool moves = move_all || b->effect;
        Expr *value = owned ? owned : binding(c, it->use->node, b);
        if (owned) {
            assert(captures.count == 1);
        } else if (moves) {
            value = capture_value(c, value);
        } else {
            const TypeKind access = it->access == CHANGE_CAPTURE ? MUT_REF : SHARED_REF;
            // The body checked the place it changes, which may be behind an immutable binding.
            value =
                make_expr(c, it->use->node, BORROW, reference_to(arena, access, b->type), value);
        }
        // One that does what it may not is taken as it was to be, as that is told.
        if (it->access == MOVE_CAPTURE && !moves) {
            moved_capture(c, it->place->node, b);
        } else if (it->access == MOVE_CAPTURE && f->called_again) {
            moved_once(c, it->place->node, b);
        } else if (it->access == MOVE_CAPTURE) {
            passing = FUNCTION_TYPE;
        } else if (it->access == CHANGE_CAPTURE && f->called_again && want.kind == SHARED_REF) {
            check_error(c, at,
                        COMBINE(arena, "the closure changes `", b->name,
                                "`, and is taken as `&fn`, which changes nothing: `&mut fn` does"));
        } else if (it->access == CHANGE_CAPTURE && passing == SHARED_REF) {
            passing = MUT_REF;
        }
        Member *m = &r->members[i];
        *m = (Member){.name = it->name,
                      .capture = b,
                      .captured_by_value = moves,
                      .type = value->type,
                      .at = b->at,
                      .index = i};
        r->needs_drop = r->needs_drop || needs_drop(m->type);
        value->label = m;
        *tail = value;
        tail = &value->next;
    }
    r->captured_types = 1;
    for (size_t j = 0; j < captures.count && r->captured_types <= TYPE_NODES_MAX; ++j) {
        const Type held = resolve_type(arena, r->members[j].type);
        if (without_reference(held).kind == UNKNOWN) {
            // One of what is wrong is wrong itself, however much it holds beside.
            r->captured_types = 1;
            break;
        }
        r->captured_types += written_types(held);
    }
    if (r->captured_types > TYPE_NODES_MAX) {
        check_error(c, n, "the type of this is " OVERSIZED);
    }
    (void)layout_fields(r);
    f->params[0] =
        (Binding){.name = "captures",
                  .function = f,
                  .at = n->first,
                  .slot = 1,
                  .type = passing == FUNCTION_TYPE ? type : reference_to(arena, passing, type)};
    if (parent->last_closure) {
        parent->last_closure->next_closure = f;
    } else {
        parent->first_closure = f;
    }
    parent->last_closure = f;
    enqueue(c->checked, f);
    return closure;
}

static void remember(Checker *c, Binding *b) {
    for (const Binding *other = c->history; other; other = other->previous) {
        if (!strcmp(b->name, other->name)) {
            b->occurrence = other->occurrence + 1;
            break;
        }
    }
    b->previous = c->history;
    c->history = b;
}
static void other_function(Checker *c, const Node *at, Function *named, const Function *target) {
    Function expected = *target;
    const Type taken = signature_type(c->arena, &expected, NULL);
    if (holds_error(taken, 0)) {
        // What is wrong there may be why it is another.
        return;
    }
    if (holds_unknown(named) && written_arity(named) == target->arity - target->effects.passed) {
        // So may what is wrong in its own, which is told there.
        abandon_inference(taken);
        return;
    }
    Function actual = *named;
    if (named->generics.count) {
        Generics g = fresh_arguments(c->arena, named->generics);
        for (size_t i = 0; i < g.count; ++i) {
            Parameter *unstated = NEW(c->arena, Parameter, 1);
            *unstated = *g.params[i];
            unstated->name = "_";
            g.args[i].type = (Type){.kind = TYPE_PARAM, .name = "_", .data.parameter = unstated};
        }
        if (!read_arguments(c, at, named->name, g, 0,
                            named->generics.count - named->effects.direct)) {
            abandon_inference(taken);
            return;
        }
        // A part that holds an error leaves the others to be told of.
        actual.result = substitute(c->arena, g, named->result);
        actual.params = NEW(c->arena, Binding, named->arity);
        for (size_t i = 0; i < named->arity; ++i) {
            actual.params[i] = named->params[i];
            actual.params[i].type = substitute(c->arena, g, named->params[i].type);
        }
    }
    type_mismatch(c, at, taken, signature_type(c->arena, &actual, NULL));
    abandon_inference(taken);
}

static bool permitted_sources(const Function *named, const Function *target) {
    for (size_t i = 0; i < named->arity; ++i) {
        const Binding *b = &named->params[i];
        if (b->source == NO_BORROW) {
            continue;
        }
        size_t j = i;
        if (b->effect) {
            j = target->arity - target->effects.passed;
            while (j < target->arity && target->params[j].effect != b->effect) {
                ++j;
            }
        }
        if (j >= target->arity ||
            (target->params[j].source != BORROW_PARAM && target->params[j].source != b->source)) {
            return false;
        }
    }
    return true;
}

// Whether `want` is known, and is nothing that a closure is taken as.
static bool takes_other(Checker *c, Type want) {
    want = without_reference(resolve_type(c->arena, want));
    return want.kind != UNKNOWN && want.kind != INFER_TYPE && want.kind != FUNCTION_TYPE &&
           !is_closure(want);
}
// Whether `stated`, which is written at `annotation`, is the type that its place has, which is told
// where it is not.
static bool holds_stated(Checker *c, const Node *annotation, Type place, Type stated) {
    const Type taken = resolve_type(c->arena, place);
    if (stated.kind == NEVER && taken.kind != NEVER && taken.kind != UNKNOWN &&
        taken.kind != INFER_TYPE) {
        // A value of `Never` fits any type, and what is stated to be one takes no other value.
        mismatch(c, annotation, taken, type_phrase(c->arena, stated));
        return false;
    }
    return require_type(c, annotation, place, stated);
}
// Tells that `b` has a name that one from `beside` to `outer` has, whichever is written first.
static void tell_twice(const Checker *c, const Binding *b, const Binding *beside,
                       const Binding *outer) {
    for (const Binding *other = beside; other != outer; other = other->outer) {
        if (strcmp(b->name, other->name) != 0) {
            continue;
        }
        const bool later = other->at->span.start < b->at->span.start;
        redeclared(c->syntax, later ? b->at : other->at, b->name, later ? other->at : b->at);
        return;
    }
}
// Takes the arguments of a closure's parameters apart, each by its pattern, past the names that the
// other parameters bind: those before `outer` are the closure's.
static void take_apart(Checker *inner, const Function *f, const Node *params, const Binding *outer,
                       Expr ***before) {
    size_t i = 1;
    for (const Node *p = params; p; p = p->next, i++) {
        const Node *pattern = required(p, R_PATTERN);
        if (pattern->kind == N_NAME || pattern->kind == N_MUT_BIND || pattern->kind == N_WILDCARD) {
            continue;
        }
        Binding *b = &f->params[i];
        const Binding *beside = inner->bindings;
        Expr *source = binding(inner, pattern, b);
        if (!copyable(b->type)) {
            source = make_expr(inner, pattern, TAKE, b->type, source);
        }
        **before = let_pattern(inner, p, pattern, source, b->type);
        *before = &(**before)->next;
        for (const Binding *part = inner->bindings; part != beside; part = part->outer) {
            tell_twice(inner, part, beside, outer);
        }
    }
}
static bool closure_params(Checker *inner, Function *f, Type want, const Function *target,
                           Function *named, bool unstated, Expr ***before) {
    const Node *p = named ? child(named->node, R_PARAMS) : child(f->node, R_PARAMS);
    const size_t count = node_count(p);
    if (target && count != target->arity - target->effects.passed) {
        if (named) {
            other_function(inner, f->node, named, target);
            return false;
        }
        check_error(inner, f->node,
                    COMBINE(inner->arena, "the closure takes ", numeral(inner->arena, count),
                            count == 1 ? " parameter where its `fn` takes "
                                       : " parameters where its `fn` takes ",
                            numeral(inner->arena, target->arity - target->effects.passed)));
        return false;
    }
    f->arity = count + 1;
    if (target) {
        f->effects = target->effects;
    }
    f->params = NEW(inner->arena, Binding, f->arity + f->effects.passed);
    memset(f->params, 0, (f->arity + f->effects.passed) * sizeof(Binding));
    const Binding *outer = inner->bindings;
    for (size_t i = 0; p; p = p->next, i++) {
        const Node *pattern = named ? NULL : required(p, R_PATTERN);
        const bool simple = named || pattern->kind == N_NAME || pattern->kind == N_MUT_BIND;
        const Token *id = named                         ? token_of(p, R_NAME)
                          : pattern->kind == N_MUT_BIND ? token_of(pattern, R_NAME)
                                                        : pattern->first;
        const Node *annotation = named ? NULL : child(p, R_TY);
        Type type = target ? target->params[i].type : unknown_type();
        if (annotation) {
            const Type stated = read_type(inner, annotation);
            if (holds_stated(inner, annotation, type, stated) && !unresolved_projection(type) &&
                stated.kind != UNKNOWN) {
                type = stated;
            }
        } else if (named && (type.kind == UNKNOWN ||
                             (!named->generics.count && unresolved_projection(type)))) {
            type = named->params[i].type;
        } else if (type.kind == UNKNOWN && !target && (unstated || takes_other(inner, want))) {
            // It is told that a closure stands there, and not also what it leaves unsaid.
            f->invalid = true;
        } else if (type.kind == UNKNOWN && !target) {
            check_error(
                inner, pattern,
                "nothing here states what the closure takes, so its parameter does, as `|x: i32|`");
        }
        Binding *b = &f->params[i + 1];
        *b = (Binding){
            .function = f,
            .name = simple ? copy_text(inner->arena,
                                       spelling(named ? named->module->syntax : inner->syntax, id))
                           : "_",
            .at = named ? f->node->first : id,
            .type = type,
            .slot = i + 2,
            .mutable = !named && pattern->kind == N_MUT_BIND,
            .outer = inner->bindings,
            .previous = inner->history};
        if (simple && !named) {
            check_binding_name(inner->syntax, b);
        }
        if (target) {
            b->from = target->params[i].from;
            b->source = target->params[i].source;
        }
        remember(inner, b);
        if (simple && !named) {
            add_open_param(inner, b);
        }
        if (simple) {
            if (!named) {
                tell_twice(inner, b, inner->bindings, outer);
            }
            inner->bindings = b;
        }
    }
    if (!named) {
        take_apart(inner, f, child(f->node, R_PARAMS), outer, before);
    }
    effect_parameters(inner, f);
    for (size_t i = count + 1; i < f->arity; i++) {
        Binding *b = &f->params[i];
        b->outer = inner->bindings;
        remember(inner, b);
        inner->bindings = b;
        assert(target);
        b->source = target->params[i - 1].source;
        b->from = target->params[i - 1].from;
    }
    return true;
}

// Leaves untold what nothing states of the arguments of `named` where its signature is wrong, which
// may be why.
static void abandon_misread(const Function *named, Generics args) {
    if (is_misread(named)) {
        abandon_arguments(args);
    }
}
// Makes `taken` the type that a function has, which states nothing where it is wrong.
static bool equate_misread(Checker *c, Type taken, Type own) {
    const bool same = equate(c->arena, taken, own);
    if (holds_error(own, 0)) {
        abandon_inference(taken);
    }
    return same;
}
// `body`, where `named` is another function than `target` takes, which is told of.
static Expr *other_body(Checker *c, Expr *body, Function *named, Generics args,
                        const Function *target) {
    other_function(c, c->function->node, named, target);
    abandon_arguments(args);
    c->function->invalid = true;
    c->function->told_wrong = true;
    return body;
}
// The call of `named` that a closure made of it is, with `args`, of which what the closure takes
// and gives states the rest.
static Expr *named_body(Checker *c, Function *named, Generics args, const Function *target) {
    Function *f = c->function;
    const Node *n = f->node;
    Expr *body = make_expr(c, n, CALL, unknown_type(), NULL);
    Expr **tail = &body->first;
    for (size_t i = 0; i < written_arity(named); i++) {
        Binding *b = &f->params[i + 1];
        infer(args, named->params[i].type, b->type);
        *tail = binding(c, n, b);
        tail = &(*tail)->next;
    }
    infer(args, named->result, f->result);
    infer_stated(c, n, args, true);
    const Type result = substitute(c->arena, args, named->result);
    if (target && f->result.kind != UNKNOWN && !could_be(f->result, result)) {
        return other_body(c, body, named, args, target);
    }
    const bool passed = pass_effects(c, n, named, args, tail);
    if (!passed) {
        // An effect that is not in force may be why nothing states one.
        abandon_arguments(args);
    }
    if (!passed || !infer_missing(c, n, args)) {
        f->invalid = true;
        body->type = result;
        return body;
    }
    abandon_misread(named, args);
    Function *call = function_instance(c->arena, named, args);
    check_embedded(c, n, call);
    // All are compared before one is bound, as nothing of another function's is stated.
    bool matches = f->result.kind == UNKNOWN || could_be(f->result, call->result);
    for (size_t i = 0; i < written_arity(named); i++) {
        matches = matches && could_be(f->params[i + 1].type, call->params[i].type);
    }
    for (size_t i = 0; matches && i < written_arity(named); i++) {
        matches = equate_misread(c, f->params[i + 1].type, call->params[i].type);
    }
    if (matches && f->result.kind != UNKNOWN) {
        matches = equate_misread(c, f->result, call->result);
    }
    // What it gives for a type parameter is held to that by the closure's body, as of any closure.
    bool is_given = false;
    if (target && matches && region_count(call->result)) {
        Function actual = *target;
        actual.result = call->result;
        signature_regions(c->arena, target, &actual);
        is_given = actual.given_count && actual.given[0] < region_count(actual.result);
    }
    if (target && (!matches || (!is_given && !permitted_sources(named, target)))) {
        return other_body(c, body, named, args, target);
    }
    if (!open_arguments(args)) {
        (void)check_bounds(c, n, named, args);
    } else if (!known_bounds_hold(c, n, args, ALL_BOUNDS)) {
        abandon_arguments(args);
    }
    body->value.callee = call;
    body->type = call->result;
    return body;
}

// A consuming call owns its captures. If the original body only borrowed them,
// a new closure holds it by value so it is destroyed after the call.
static Expr *called_once(Checker *c, const Node *n, Expr *value, const Function *original,
                         Type want) {
    Arena *arena = c->arena;
    Function *wrapper = NEW(arena, Function, 1);
    *wrapper =
        (Function){.module = c->module,
                   .package = c->function->package,
                   .enclosing = c->function->enclosing ? c->function->enclosing : c->function,
                   .node = n,
                   .name = c->function->name,
                   .generics = c->generics,
                   .owner = c->function->owner,
                   .waits = original->waits,
                   .result = original->result,
                   .arity = original->arity,
                   .params = NEW(arena, Binding, original->arity),
                   .effects = original->effects,
                   .callable = want};
    Binding *held = NEW(arena, Binding, 1);
    *held = (Binding){.function = c->function,
                      .name = "closure",
                      .at = n->first,
                      .mutable = true,
                      .type = value->type};
    remember(c, held);
    Expr *callee = closure_receiver(c, n, binding(c, n, held));
    Expr **tail = &callee->next;
    for (size_t i = 1; i < wrapper->arity; ++i) {
        Binding *param = &wrapper->params[i];
        *param = original->params[i];
        param->function = wrapper;
        param->outer = NULL;
        remember(c, param);
        *tail = binding(c, n, param);
        tail = &(*tail)->next;
    }
    wrapper->body = make_expr(c, n, CALL_FN, wrapper->result, callee);
    wrapper->body->value.callee = signature_of(original->callable);
    return environment(c, wrapper, want, value);
}

static void check_passing(Checker *c, const Node *n, const Function *f, TypeKind passing) {
    const Type receiver = f->params[0].type;
    if (!reference(receiver) && passing != FUNCTION_TYPE) {
        check_error(c, n,
                    "this closure gives away what it captured, so it is called once: `.move()` "
                    "gives it, as a `fn`");
    } else if (receiver.kind == MUT_REF && passing == SHARED_REF) {
        check_error(c, n,
                    "this closure changes what it captured, and is taken as one that changes "
                    "nothing: `&mut` lends it, as a `&mut fn`");
    }
}
// Whether a closure of the type `actual` is one of `target` as well. Which references a call keeps
// is asked of what both are known to be, so what one leaves open is bound by the other first.
static bool is_taken_as(Checker *c, Type actual, Type target) {
    if ((actual.open || target.open) && could_be(target, actual)) {
        (void)equate(c->arena, target, actual);
        actual = resolve_type(c->arena, actual);
        target = resolve_type(c->arena, target);
        if (actual.kind != FUNCTION_TYPE || target.kind != FUNCTION_TYPE) {
            // Of a part that is wrong, which was told where it stands, the whole is not known.
            return true;
        }
    }
    return accepts_regions(signature_of(actual), signature_of(target));
}
static Type closure_as(Checker *c, const Node *n, Type closure, Type target, TypeKind passing) {
    Function *f = named_record(closure)->closure;
    Type actual = f->callable;
    if (target.threads != LOCAL_ONLY && actual.threads != target.threads) {
        (void)check_threads(c, n, closure, target.threads);
        const Type marked = thread_type(c->arena, actual, target.threads);
        if (could_be(target, marked)) {
            actual = marked;
        }
    }
    // How it is passed is asked where what it gives is wrong too.
    if (signature_of(actual)->result.kind != UNKNOWN) {
        if (signature_of(target)->result.kind == UNKNOWN &&
            signature_of(target)->arity == signature_of(actual)->arity) {
            target = actual;
        } else if (!is_taken_as(c, actual, target) && !require_type(c, n, target, actual)) {
            return target;
        }
    }
    check_passing(c, n, f, passing);
    return target;
}
Expr *coerce_closure(Checker *c, const Node *n, Expr *value, Type want) {
    const Type closure = without_reference(value->type);
    const Type target = without_reference(want);
    if (!record_if_any(closure) || !named_record(closure)->closure ||
        target.kind != FUNCTION_TYPE || (reference(value->type) && !reference(want))) {
        return value;
    }
    const Function *f = named_record(closure)->closure;
    const Type fitted = closure_as(c, n, closure, target, want.kind);
    if (signature_of(fitted) != signature_of(target)) {
        want = reference(want) ? reference_to(c->arena, want.kind, fitted) : fitted;
    }
    if (reference(want)) {
        if (!reference(value->type)) {
            value = borrow(c, n, value, want.kind);
        }
        return make_expr(c, n, ERASE, want, value);
    }
    if (reference(f->params[0].type) && !reference(value->type)) {
        value = called_once(c, n, value, f, want);
    }
    return make_expr(c, n, OWN, want, value);
}
Expr *closure_receiver(Checker *c, const Node *n, Expr *value) {
    const Type type = without_reference(value->type);
    if (!record_if_any(type) || !named_record(type)->closure) {
        return value;
    }
    Function *f = named_record(type)->closure;
    Type want = f->callable;
    Type env = f->params[0].type;
    if (reference(value->type)) {
        value = deref(c, n, value);
    }
    if (reference(env)) {
        want = reference_to(c->arena, env.kind, want);
    } else {
        value = given(c, value, type, RETURNED);
    }
    return coerce_closure(c, n, value, want);
}

// Also in a closure inside it, whose own result may be that of the one around it.
static bool has_exit(const Node *n) {
    if (n->kind == N_TRY || n->kind == N_FAIL || n->kind == N_RETURN) {
        return true;
    }
    for (size_t i = 0; i < n->count; i++) {
        const Field *field = &n->fields[i];
        if (field->kind == CHILD || field->kind == LIST) {
            for (const Node *child_node = field->value.node; child_node;
                 child_node = child_node->next) {
                if (has_exit(child_node)) {
                    return true;
                }
                if (field->kind == CHILD) {
                    break;
                }
            }
        }
    }
    return false;
}
// What a closure of the body `body` returns, which its `fn` says is `result`. Where nothing states
// all of that yet and the body stands in braces or has an exit, what takes the result of the call
// that the closure is an argument of does, as the type of `let x: Option<i32> = made(|| find()? +
// 1)`.
static Type stated_result(Checker *c, Type result, const Node *body) {
    result = resolve_type(c->arena, result);
    if (c->called && result.open && (body->kind == N_BLOCK || has_exit(body))) {
        const Type given = substitute(c->arena, c->called->args, c->called->result);
        if (could_be(c->called->want, given)) {
            (void)equate(c->arena, given, c->called->want);
        }
        result = resolve_type(c->arena, result);
    }
    return result;
}
// Whether the place of the call that takes the closure is wrong, and could have stated what the
// call leaves open of its result.
static bool called_wrong(const Checker *c) {
    if (!c->called || !c->called->wrong_place) {
        return false;
    }
    const Type result = substitute(c->arena, c->called->args, c->called->result);
    return resolve_type(c->arena, result).open;
}
// Whether `result`, of the `fn` that a closure is given as, is told of: it is wrong, or what would
// state it is the wrong place of the call that takes the closure.
static bool states_nothing(const Checker *c, Type result) {
    const Type known = resolve_type(c->arena, result);
    return known.kind == UNKNOWN || (known.open && c->called && c->called->wrong_place);
}
Expr *check_closure(Checker *c, const Node *n, Expect expect, Function *named) {
    // What the place is of is told, and says nothing of the closure but that its body is checked.
    const bool misplaced = expect.state == MISPLACED;
    const bool unstated = misplaced || called_wrong(c);
    if (misplaced && named) {
        return wrong_expr(c, n, NULL);
    }
    const bool boxed = expect.boxed_fn != NULL;
    const Type want = boxed ? reference_to(c->arena, SHARED_REF, *expect.boxed_fn) : expect.want;
    const Type expected = without_reference(want);
    const Function *target = expected.kind == FUNCTION_TYPE ? signature_of(expected) : NULL;
    if (named) {
        signature(c->checked, named);
        bool unread = false;
        const ShaderStage started =
            stage_of(named) == V_GPU ? started_by(c, named, n, &unread) : NOT_STARTED;
        if (started != NOT_STARTED) {
            return shader_value(c, n, named, started);
        }
        if (unread) {
            return wrong_expr(c, n, NULL);
        }
        refuse_elsewhere(c, n, named);
        if (named->intrinsic == TEST_ASSERT) {
            check_error(c, n,
                        "`test_assert` is no value: what it is given is evaluated in the tests "
                        "alone, where it is called");
            return wrong_expr(c, n, NULL);
        }
        const bool external = !target && c_function(named);
        if (external && variadic_function(named) && !is_misread(named)) {
            check_error(c, n,
                        "a function that takes more arguments, past `...`, is no value: no "
                        "`extern fn` type says so");
            return wrong_expr(c, n, NULL);
        }
        if (external) {
            if (!read_arguments(c, n, named->name, (Generics){0}, 0, 0)) {
                return wrong_expr(c, n, NULL);
            }
            Expr *unused = NULL;
            (void)pass_effects(c, n, named, (Generics){0}, &unused);
            if (is_misread(named)) {
                return wrong_expr(c, n, NULL);
            }
            Expr *address =
                make_expr(c, n, FUNCTION_ADDRESS, signature_type(c->arena, named, NULL), NULL);
            address->value.callee = named;
            return address;
        }
        if (want.kind == EXTERN_FUNCTION) {
            check_error(c, n,
                        "a function is given to C where it is declared `extern fn`, by which it is "
                        "called as C's are");
            return wrong_expr(c, n, NULL);
        }
        if (tag_of(named->node, R_SAFETY) == V_UNSAFE) {
            check_error(c, n,
                        "an `unsafe fn` is no value of a `fn` type, which is called outside an "
                        "`unsafe` block");
            return wrong_expr(c, n, NULL);
        }
        if (held_to_none(named)) {
            return wrong_expr(c, n, NULL);
        }
        // Where no `fn` is taken, all that is known of its type is what it writes.
        if (!target && holds_unknown(named)) {
            return wrong_expr(c, n, NULL);
        }
    }
    const bool waits = named ? named->waits : tag_of(n, R_ASYNCNESS) == V_ASYNC;
    if (waits && !target && !misplaced) {
        check_error(c, n,
                    "an `async` closure or function is a value only where an `async fn` is taken, "
                    "as its run lies in what holds it");
        return wrong_expr(c, n, NULL);
    }
    if (target && waits != target->waits) {
        if (named) {
            other_function(c, n, named, target);
        } else {
            check_error(
                c, n,
                waits ? "a `fn` that is not `async` is taken here, and nothing awaits this closure"
                      : "an `async fn` is taken here, whose closure is written `async ||`");
        }
        return wrong_expr(c, n, NULL);
    }
    const size_t before = c->syntax->problems.error_count;
    Function *root = c->function->enclosing ? c->function->enclosing : c->function;
    Function *f = NEW(c->arena, Function, 1);
    *f =
        (Function){.module = c->module,
                   .package = c->function->package,
                   .enclosing = root,
                   .waits = waits,
                   .called_again = reference(want) && without_reference(want).kind == FUNCTION_TYPE,
                   .node = n,
                   .name = root->name,
                   .generics = c->generics,
                   .owner = c->function->owner,
                   .result = target ? target->result : unknown_type(),
                   .misread_result = misplaced || (target && states_nothing(c, target->result))};
    Checker inner = *c;
    inner.function = f;
    inner.frame = NULL;
    Expr *prefix = NULL, **tail = &prefix;
    // Constrain the written parameters of a named function independently of
    // the effects it captures at the conversion site.
    Function inferred = {0};
    const Generics opened = named ? fresh_arguments(c->arena, named->generics) : (Generics){0};
    if (named && !read_arguments(c, n, named->name, opened, 0,
                                 named->generics.count - named->effects.direct)) {
        return wrong_expr(c, n, NULL);
    }
    if (named && is_misread(named)) {
        root->calls_misread = true;
    }
    if (named && !target && named->generics.count > named->effects.direct) {
        Generics args = opened;
        args.count -= named->effects.direct;
        abandon_misread(named, args);
        if (!infer_missing(c, n, args)) {
            return wrong_expr(c, n, NULL);
        }
        infer_stated(c, n, args, true);
        inferred.arity = written_arity(named);
        inferred.params = NEW(c->arena, Binding, inferred.arity);
        for (size_t i = 0; i < inferred.arity; i++) {
            inferred.params[i] = named->params[i];
            inferred.params[i].type = substitute(c->arena, args, named->params[i].type);
        }
        f->result = substitute(c->arena, args, named->result);
        target = &inferred;
    }
    if (named && !named->generics.count && unresolved_projection(f->result)) {
        f->result = named->result;
    }
    if (!closure_params(&inner, f, want, target, named, unstated, &tail)) {
        return wrong_expr(c, n, NULL);
    }
    const Node *ret = named ? NULL : child(n, R_RET);
    if (ret) {
        const Type stated = read_type(&inner, ret);
        // Where its place has another, no telling which is meant, so the body is held to neither.
        f->result = holds_stated(&inner, ret, f->result, stated) ? stated : unknown_type();
        f->misread_result = f->misread_result || f->result.kind == UNKNOWN;
    }
    const bool valid_params = before == c->syntax->problems.error_count;
    if (!named && !ret) {
        f->result = stated_result(c, f->result, required(n, R_BODY));
    }
    f->gives = named ? LI_NONE : form_of(resolve_type(c->arena, f->result));
    Expect returned = expects(f->result, RETURNED);
    if (f->result.kind == UNIT) {
        returned.use = DISCARD;
    } else if (f->gives && required(n, R_BODY)->kind == N_BLOCK) {
        returned = end_expect(&inner);
    }
    if (misplaced) {
        returned.state = MISPLACED;
    }
    Expr *body = named ? named_body(&inner, named, opened, target)
                       : check_as(&inner, required(n, R_BODY), returned);
    if (f->result.kind == UNKNOWN && !f->misread_result) {
        f->result = body->type;
    } else {
        f->result = resolve_type(c->arena, f->result);
    }
    if (prefix) {
        *tail = body;
        body = make_expr(&inner, n, BLOCK, body->type, prefix);
    }
    f->body = body;
    c->history = inner.history;
    if (f->invalid || before != c->syntax->problems.error_count) {
        c->function->invalid = true;
        f->invalid = true;
        f->told_wrong = f->told_wrong || !valid_params;
    }
    bool captures_result = !target && holds_reference(f->result);
    if (captures_result && named) {
        // What a function says its result depends on, which it captures where that is an effect's.
        captures_result = false;
        for (size_t i = 0; i < named->arity; ++i) {
            const Binding *b = &named->params[i];
            if (b->effect) {
                captures_result = captures_result || b->source != NO_BORROW;
            } else {
                f->params[i + 1].source = b->source;
            }
        }
    } else if (captures_result) {
        for (size_t i = 1; i < f->arity; ++i) {
            if (holds_reference(f->params[i].type)) {
                f->params[i].source = BORROW_PARAM;
                captures_result = false;
            }
        }
    }
    Function *sig = NEW(c->arena, Function, 1);
    // Its own parameters, whose types stay as they are known now: by what is inferred later, their
    // regions are told from those that the `fn` writes.
    *sig = (Function){.node = n,
                      .waits = f->waits,
                      .name = "this `fn`",
                      .module = f->module,
                      .result = f->result,
                      .params = NEW(c->arena, Binding, f->arity - 1),
                      .arity = f->arity - 1,
                      .effects = f->effects};
    memcpy(sig->params, f->params + 1, sig->arity * sizeof(*sig->params));
    if (target) {
        signature_regions(c->arena, target, sig);
    } else if (captures_result) {
        size_t *positions = NEW(c->arena, size_t, region_count(f->result));
        sig->given_count = region_count(f->result);
        sig->given = positions;
        for (size_t j = 0; j < sig->given_count; ++j) {
            positions[j] = j;
        }
    }
    f->callable = signature_type(c->arena, sig, NULL);
    if (target && !boxed) {
        f->callable = thread_type(c->arena, f->callable, expected.threads);
    }
    const size_t prior = c->syntax->problems.error_count;
    Expr *closure = environment(c, f, want, NULL);
    if (record_of(closure->type)->captured_types > TYPE_NODES_MAX) {
        f->invalid = true;
        return wrong_expr(c, n, NULL);
    }
    if (prior != c->syntax->problems.error_count) {
        // Its type is known whatever it may not capture.
        f->invalid = true;
        c->function->invalid = true;
    }
    if (misplaced || !valid_params) {
        // What it is made of is still a part of the body around it.
        c->function->invalid = true;
        return wrong_expr(c, n, closure);
    }
    return target && !boxed ? coerce_closure(c, n, closure, want) : closure;
}

Expr *fit_dynamic(Checker *c, const Node *n, Type want, Expr *value) {
    const Type from = value->type;
    Type given = from, target = want;
    const bool box = is_lang(want, LI_BOX);
    if (box) {
        given = boxed_type(from);
        target = boxed_type(want);
        if (!unsized(target) || given.kind == UNKNOWN ||
            !equate(c->arena, box_allocator(want), box_allocator(from))) {
            return value;
        }
    } else if (reference(want) && want.kind == from.kind) {
        given = *element_of(from);
        target = *element_of(want);
    }
    if (given.kind == target.kind && (given.kind == DYN_TYPE || given.kind == FUNCTION_TYPE)) {
        if (!weaker(target, given)) {
            if (target.kind == DYN_TYPE &&
                object_bound(target)->trait != object_bound(given)->trait &&
                may_upcast(target, given)) {
                if (!check_threads(c, n, given, target.threads)) {
                    c->function->invalid = true;
                }
                return make_expr(c, n, ERASE, want, value);
            }
            return value;
        }
        if (target.kind == FUNCTION_TYPE &&
            signature_of(given)->given_count < signature_of(target)->given_count &&
            accepts_regions(signature_of(given), signature_of(target))) {
            return make_expr(c, n, UNMARK, want, value);
        }
        if (target.threads != given.threads) {
            given.threads = target.threads;
            if (same_type(given, target)) {
                return make_expr(c, n, UNMARK, want, value);
            }
        }
        if (target.kind == DYN_TYPE && bound_if_any(given) != bound_if_any(target) &&
            object_bound(given)->trait != object_bound(target)->trait &&
            has_supertrait(given, object_bound(target)->trait)) {
            if (target.open) {
                const Bound need = asked_behind(c->arena, target, given);
                (void)stated_other(c->arena, &need);
                want = resolve_type(c->arena, want);
                target = box ? boxed_type(want) : *element_of(want);
            }
            if (!target.open && !may_upcast(target, given)) {
                (void)check_erasure(c, n, target, given);
                return wrong_expr(c, n, value);
            }
            return make_expr(c, n, ERASE, want, value);
        }
    }
    if (!box) {
        return value;
    }
    if (target.kind == SLICE_TYPE && given.kind == ARRAY_TYPE &&
        can_unsize(c->arena, target, given)) {
        return make_expr(c, n, UNSIZE, want, value);
    }
    if (target.kind == DYN_TYPE && given.kind != DYN_TYPE && !unsized(given)) {
        if (!target.open && !given.open && !check_erasure(c, n, target, given)) {
            c->function->invalid = true;
        }
        return make_expr(c, n, ERASE, want, value);
    }
    if (target.kind == FUNCTION_TYPE && is_closure(given)) {
        (void)closure_as(c, n, given, target, SHARED_REF);
        return make_expr(c, n, ERASE, want, value);
    }
    return value;
}
