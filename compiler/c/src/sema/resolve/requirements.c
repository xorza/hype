#include "requirements.h"
#include "base/arena.h"
#include "checker.h"
#include "generics.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/stated.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "sema/types/variance.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "stated_types.h"
#include "syntax/node.h"
#include "syntax/token.h"

typedef struct TypeUse TypeUse;

struct TypeUse {
    const Node *at;
    Module *module;
    Generics args;
    bool named;
    TypeUse *next;
};

bool check_threads(Checker *c, const Node *n, Type type, ThreadMarks marks) {
    for (unsigned bit = CAN_SEND; bit <= CAN_SHARE; bit *= 2) {
        if ((unsigned)marks & bit) {
            Bound goal =
                thread_goal(c->arena, c->checked, bit == CAN_SEND ? LI_SEND : LI_SYNC, type);
            if (goal.trait && !check_requirement(c, n, &goal)) {
                return false;
            }
        }
    }
    return true;
}

bool check_requirement(Checker *c, const Node *n, const Bound *bound) {
    if (!inferred(bound->args)) {
        return false;
    }
    const Selection result = select_bound(c->arena, bound);
    if (result.kind != MISSING) {
        return true;
    }
    const Bound *cause = result.cause;
    const Bound *failed = cause ? cause : bound;
    const Type type = failed->args.args[0].type;
    if (error_among(failed->args, 0) ||
        (type.kind == TYPE_PARAM && type_parameter(type)->invalid_bound)) {
        return false;
    }
    const char *prefix = is_closure(type)
                             ? "a closure does not implement `"
                             : combine(c->arena, "`", type.name, "` does not implement `");
    Problem problem = {.span = n->kind == N_ASSOC_TYPE || n->kind == N_STATED_TYPE
                                   ? token_of(n, R_NAME)->span
                                   : span_of(n),
                       .text = combine(c->arena, prefix, bound_name(c->arena, failed), "`")};
    if (bound->module && bound->at && bound->at->kind != N_TRAIT) {
        const Syntax *of = bound->module->syntax;
        problem = with_note(c->arena, problem,
                            bound->at->kind == N_EFFECT
                                ? note_at(of, token_of(bound->at, R_NAME)->span,
                                          "threads share what implements this effect")
                                : note_at(of, span_of(bound->at), "required by this bound"));
    }
    problem = with_notes(c->arena, problem, result.trace, result.steps);
    if (result.reason == STATES_OTHER) {
        problem = stating_other(c, problem, result.other);
    } else if (result.reason == CLOSE_ARGUMENT) {
        problem.text = combine(
            c->arena, problem.text,
            ": a parameter of the impl is given a must-close type, and is not marked `@must_close`",
            "");
    } else if (result.reason != NO_PROOF) {
        const char *start =
            combine(c->arena, result.reason == OPEN_FIELDS ? "whether `" : "finding whether `",
                    type.name, "` implements `");
        const char *reason = result.reason == TOO_DEEP ? "` follows more than 128 impls"
                             : result.reason == GOAL_TOO_LARGE
                                 ? "` asks it of one " OVERSIZED
                                 : "` is not known here: which fields it has, its arguments say";
        problem.text = combine(c->arena, start, bound_name(c->arena, failed), reason);
    } else if (thread_trait(failed->trait->lang) &&
               (type.kind == DYN_TYPE || type.kind == FUNCTION_TYPE)) {
        problem.text = combine(c->arena, problem.text, ", as it does not end with `+ ",
                               combine(c->arena, bound_name(c->arena, failed), "`", ""));
    }
    diagnose(c->syntax, problem);
    return false;
}

bool satisfies_bounds(Checker *c, const Node *n, Generics args, size_t first) {
    bool valid = true;
    for (size_t i = first; i < args.count; ++i) {
        const Parameter *p = args.params[i];
        const Type type = args.args[i].type;
        if (type.kind == UNKNOWN || unbound_number(type) ||
            (type.kind == TYPE_PARAM && type_parameter(type)->invalid_bound)) {
            continue;
        }
        for (const Bound *b = p->bounds; b; b = b->next) {
            if (b->inherited) {
                continue;
            }
            const Bound needed = asked_by(c->arena, b, args);
            if (!check_requirement(c, n, &needed)) {
                if (open_arguments(args)) {
                    // The rest are asked of what is given up on here.
                    return false;
                }
                valid = false;
            }
        }
    }
    return valid;
}

// Whether each bound that is of arguments known already may hold, where others are open. One that
// nothing meets, whatever those are, is told of in their place.
bool known_bounds_hold(Checker *c, const Node *n, Generics args, AskedBounds asked) {
    args = substitute_arguments(c->arena, (Generics){0}, args);
    if (wrong_argument(args)) {
        return true;
    }
    for (size_t i = 0; i < args.count; ++i) {
        for (const Bound *b = args.params[i]->bounds; b; b = b->next) {
            if (b->inherited || (asked == STATING_BOUNDS && !states_parameter(b))) {
                continue;
            }
            const Bound needed = asked_by(c->arena, b, args);
            if (!error_among(needed.args, 0) && !bound_may_hold(c->arena, &needed) &&
                !check_requirement(c, n, &needed)) {
                return false;
            }
        }
    }
    return true;
}

bool require_bounds(Checker *c, const Node *at, Generics args) {
    if (c->layout && c->layout->derived) {
        return true;
    }
    for (size_t i = 0; i < args.count; ++i) {
        const Parameter *param = args.params[i];
        if (param->node->kind == N_TYPE_PARAM && child(param->node, R_BOUND)) {
            if (has_read(c->checked, IMPLS_READ)) {
                return satisfies_bounds(c, at, args, 0);
            }
            // A type can mention a bound before its impl has been read.
            TypeUse *use = NEW(c->arena, TypeUse, 1);
            *use = (TypeUse){.at = at,
                             .module = c->module,
                             .args = args,
                             .named = c->collect && c->collect->first,
                             .next = c->checked->uses};
            c->checked->uses = use;
            return true;
        }
    }
    return true;
}

void check_type_uses(Checker *c) {
    Checker use = {.arena = c->arena, .checked = c->checked};
    for (const TypeUse *p = c->checked->uses; p; p = p->next) {
        use.module = p->module;
        use.syntax = p->module->syntax;
        Generics args = p->args;
        if (p->named) {
            args = substitute_arguments(c->arena, c->checked->named.values, args);
            if (!inferred(args)) {
                continue;
            }
        }
        (void)satisfies_bounds(&use, p->at, args, 0);
    }
    c->checked->uses = NULL;
    check_stated_uses(c);
}

// Holds each type of `args` that is known to what its parameter of `function` takes: one with no
// size, or one that is must-close.
bool check_arguments(Checker *c, const Node *n, const Function *function, Generics args) {
    // The type of an effect's implementation is held where `with` gives it, once for all that use
    // it.
    if (is_effect(function->trait)) {
        return true;
    }
    args.count -= function->effects.direct;
    bool valid = true;
    // One that the call writes was held to its parameter as it was read.
    const Node *callee = n->kind == N_CALL ? required(n, R_CALLEE) : n;
    const Node *given = callee->kind == N_GENERIC ? child(callee, R_ARGS) : NULL;
    const Node *path = callee->kind == N_GENERIC ? required(callee, R_BASE) : callee;
    const Node *base = path->kind == N_FIELD ? required(path, R_BASE) : NULL;
    const size_t of_owner = base && base->kind == N_GENERIC ? node_count(child(base, R_ARGS)) : 0;
    for (size_t i = 0; i < args.count; ++i) {
        if (i >= function->impl_count && given) {
            given = given->next;
            continue;
        }
        const Parameter *p = args.params[i];
        const Type type = args.args[i].type;
        if (type.kind == UNKNOWN || type.open || holds_error(type, 0) || type.kind == UNBOUND_INT ||
            type.kind == UNBOUND_FLOAT) {
            continue;
        }
        const Node *at = function->impl_count ? n : callee;
        const char *name = function->name;
        if (i < function->impl_count && record_if_any(function->owner) && !function->trait) {
            const Record *master = named_record(function->owner)->item->value.record;
            const Generics g = named_record(function->owner)->generics;
            const Parameter *declared = NULL;
            bool is_read = false;
            for (size_t j = 0; j < g.count; ++j) {
                if (g.args[j].type.kind == TYPE_PARAM && parameter_if_any(g.args[j].type) == p) {
                    declared = master->generics.params[j];
                    is_read = j < of_owner;
                    break;
                }
            }
            // The `impl` may take less than the type does, as that of `Box.new`.
            if (is_read && (p->unsized || !declared->unsized) &&
                (p->must_close || !declared->must_close)) {
                continue;
            }
            if (declared && (must_close(type) ? !declared->must_close : !declared->unsized)) {
                if (has_receiver(function)) {
                    continue;
                }
                name = named_record(function->owner)->item->name;
                if (n->kind == N_CALL && base) {
                    at = base;
                }
            }
        }
        // The first of a trait's is its `Self`.
        if (!(function->trait && i <= of_owner) && !accepts_argument(c, at, name, p, type)) {
            valid = false;
        }
    }
    return valid;
}

bool check_bounds(Checker *c, const Node *n, const Function *function, Generics args) {
    if (is_effect(function->trait)) {
        return true;
    }
    const bool valid = check_arguments(c, n, function, args);
    args.count -= function->effects.direct;
    // Of one that is wrong, or that nothing states, the rest is not asked.
    return (wrong_argument(args) || satisfies_bounds(c, n, args, 0)) && valid;
}
