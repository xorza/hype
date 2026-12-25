#include "dynamic.h"
#include "effects.h"
#include "instance.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

enum { DEPTH_LIMIT = 128, CACHE_BUCKETS = 127 };
struct Solution {
    Generics goal;
    Selection result;
    Solution *next;
};
static bool provided(Lang lang, Type type) {
    const bool integer = type.kind == SIGNED || type.kind == UNSIGNED;
    const bool number = integer || type.kind == FLOAT;
    switch (lang) {
    case LI_NEG:
        return number && type.kind != UNSIGNED;
    case LI_ADD:
    case LI_ADD_ASSIGN:
    case LI_SUB:
    case LI_SUB_ASSIGN:
    case LI_MUL:
    case LI_MUL_ASSIGN:
    case LI_DIV:
    case LI_DIV_ASSIGN:
        return number;
    case LI_REM:
    case LI_REM_ASSIGN:
        return integer;
    case LI_ORD:
        return integer || type.kind == CHARACTER;
    case LI_EQ:
    case LI_SHOW:
        return number || type.kind == BOOLEAN || type.kind == CHARACTER;
    case LI_PARSE:
        return number;
    default:
        return false;
    }
}
static bool builtin(const Bound *goal) {
    const Type type = goal->args.args[0].type;
    const Lang lang = goal->trait->lang;
    if (lang == LI_COPY && type.kind != TYPE_PARAM && type.kind != STRUCT_TYPE &&
        type.kind != ENUM_TYPE) {
        return copyable(type);
    }
    if (!provided(lang, type)) {
        return false;
    }
    for (size_t i = 1; i < goal->args.count; ++i) {
        if (!same_type(type, goal->args.args[i].type)) {
            return false;
        }
    }
    return true;
}
static Selection solve(Arena *arena, const Bound *goal, size_t depth);

static Selection explain(Arena *arena, Selection result, Note note) {
    enum { TRACE_LIMIT = 8 };
    const size_t held = result.steps < TRACE_LIMIT ? result.steps : TRACE_LIMIT - 1;
    Note *trace = NEW(arena, Note, held + 1);
    trace[0] = note;
    if (held) {
        memcpy(trace + 1, result.trace, held * sizeof(*trace));
    }
    result.trace = trace;
    result.steps = held + 1;
    return result;
}
static Selection requirements(Arena *arena, const Implementation *impl, Generics args,
                              size_t depth) {
    bool provisional = false;
    for (size_t i = 0; i < args.count; ++i) {
        const Parameter *p = args.params[i];
        for (const Bound *b = p->bounds; b; b = b->next) {
            Bound needed = *b;
            needed.args = substitute_arguments(arena, args, b->args);
            Selection selected = solve(arena, &needed, depth + 1);
            provisional = provisional || selected.provisional;
            if (selected.kind == MISSING) {
                if (!selected.cause) {
                    Bound *why = NEW(arena, Bound, 1);
                    *why = needed;
                    selected.cause = why;
                }
                if (impl->header.at) {
                    selected = explain(arena, selected,
                                       (Note){&impl->module->syntax.file, span_of(impl->header.at),
                                              "required by this impl"});
                }
                return selected;
            }
        }
    }
    return (Selection){.kind = IMPLEMENTED, .impl = impl, .args = args, .provisional = provisional};
}
static bool thread_trait(Lang lang) {
    return lang == LI_SEND || lang == LI_SYNC;
}
static Bound thread_goal(Arena *arena, const Checked *checked, Lang lang, Type type) {
    const Item *item = checked->lang.items[lang];
    if (!item || item->value.trait->generics.count != 1) {
        return (Bound){0};
    }
    Trait *trait = item->value.trait;
    Generics g = fresh_arguments(arena, trait->generics);
    g.args[0].type = type;
    return (Bound){.trait = trait, .args = g};
}
bool check_threads(Checker *c, const Node *n, Type type, ThreadMarks marks) {
    for (unsigned bit = CAN_SEND; bit <= CAN_SHARE; bit *= 2) {
        if (marks & bit) {
            Bound goal =
                thread_goal(c->arena, c->checked, bit == CAN_SEND ? LI_SEND : LI_SYNC, type);
            if (goal.trait && !check_requirement(c, n, &goal)) {
                return false;
            }
        }
    }
    return true;
}
static Selection held_type(Arena *arena, const Checked *checked, Lang which, Type type,
                           size_t depth) {
    const Bound goal = thread_goal(arena, checked, which, type);
    if (!goal.trait) {
        return (Selection){.kind = BUILT_IN};
    }
    Selection s = solve(arena, &goal, depth + 1);
    if (s.kind == MISSING && !s.cause) {
        Bound *why = NEW(arena, Bound, 1);
        *why = goal;
        s.cause = why;
    }
    return s;
}
static Selection structural(Arena *arena, const Bound *goal, size_t depth) {
    const Type type = goal->args.args[0].type;
    const Lang which = goal->trait->lang;
    const Checked *checked = goal->trait->checked;
    switch (type.kind) {
    case UNKNOWN:
    case INFER_TYPE:
    case UNIT:
    case NEVER:
    case BOOLEAN:
    case CHARACTER:
    case SIGNED:
    case UNSIGNED:
    case FLOAT:
    case STR_TYPE:
        break;
    case SHARED_REF:
        return held_type(arena, checked, LI_SYNC, *type.element, depth);
    case MUT_REF:
    case ARRAY_TYPE:
    case SLICE_TYPE:
        return held_type(arena, checked, which, *type.element, depth);
    case STRUCT_TYPE:
    case ENUM_TYPE:
    case TUPLE_TYPE: {
        const Record *r = type.record;
        if (r->derived && depends_on_arguments(type) && !type.variable) {
            return (Selection){.reason = OPEN_FIELDS};
        }
        bool provisional = false;
        for (size_t i = 0; i < r->count; i++) {
            const Member *field = &r->members[i];
            if (field->capture && field->capture->effect) {
                const Trait *effect = field->capture->effect;
                if (effect->exclusive) {
                    return (Selection){.exclusive = effect};
                }
                continue;
            }
            Selection failed = held_type(arena, checked, which, field->type, depth);
            if (failed.kind == MISSING) {
                if (field->capture && r->closure) {
                    failed = explain(
                        arena, failed,
                        (Note){&r->closure->module->syntax.file, r->closure->node->first->span,
                               combine(arena, "this closure captures `", field->name, "`")});
                } else if (field->declaration && r->item) {
                    failed = explain(arena, failed,
                                     (Note){&r->item->module->syntax.file,
                                            span_of(required(field->declaration, R_NAME)),
                                            "held by this field"});
                }
                return failed;
            }
            provisional = provisional || failed.provisional;
        }
        return (Selection){.kind = BUILT_IN, .provisional = provisional};
    }
    case DYN_TYPE:
    case FUNCTION_TYPE:
        if (type.kind == DYN_TYPE && is_effect(type.dynamic->trait) &&
            !type.dynamic->trait->exclusive) {
            break;
        }
        if (type.threads == BOTH_MARKS ||
            type.threads == (which == LI_SEND ? CAN_SEND : CAN_SHARE)) {
            break;
        }
        return (Selection){0};
    default:
        return (Selection){0};
    }
    return (Selection){.kind = BUILT_IN};
}

static Selection search(Arena *arena, const Bound *goal, size_t depth) {
    const Type type = goal->args.args[0].type;
    if (goal->trait->lang == LI_INTO_ITERATOR) {
        const Item *item = goal->trait->checked->lang.items[LI_ITERATOR];
        if (item && item->value.trait && item->value.trait->generics.count == 1) {
            const Bound iter = goal_for(arena, item->value.trait, type);
            if (solve(arena, &iter, depth + 1).kind != MISSING) {
                return (Selection){.kind = BUILT_IN};
            }
        }
    }
    if (type.kind == DYN_TYPE) {
        const Bound *bound = dynamic_bound(type, goal->trait);
        if (bound) {
            Generics requested = goal->args, actual = bound->args;
            ++requested.args;
            ++actual.args;
            --requested.count;
            --actual.count;
            if (same_arguments(requested, actual)) {
                return (Selection){.kind = ASSUMED};
            }
        }
    }
    if (type.kind == TYPE_PARAM) {
        for (const Bound *b = type.parameter->bounds; b; b = b->next) {
            if (b->trait == goal->trait && same_arguments(b->args, goal->args)) {
                return (Selection){.kind = ASSUMED};
            }
        }
    }
    if (builtin(goal)) {
        return (Selection){.kind = BUILT_IN};
    }
    Selection result = {0};
    bool explicit_impl = false;
    for (const Implementation *impl = goal->trait->impls; impl; impl = impl->next) {
        const Generics header = impl->header.args;
        const Type pattern = header.args[0].type;
        if (pattern.kind != TYPE_PARAM && pattern.kind != type.kind) {
            continue;
        }
        if (type.record && pattern.record && pattern.record->item == type.record->item) {
            explicit_impl = true;
        }
        Generics args = fresh_arguments(arena, impl->generics);
        for (size_t i = 0; i < header.count; ++i) {
            infer(args, header.args[i].type, goal->args.args[i].type);
        }
        if (!inferred(args)) {
            continue;
        }
        Generics found = substitute_arguments(arena, args, header);
        if (same_arguments(found, goal->args)) {
            result = requirements(arena, impl, args, depth);
            if (result.kind != MISSING) {
                return result;
            }
        }
    }
    if (thread_trait(goal->trait->lang) && !explicit_impl) {
        return structural(arena, goal, depth);
    }
    return result;
}

static size_t hash_goal(Generics g) {
    size_t hash = 0;
    for (size_t i = 0; i < g.count; ++i) {
        const Type type = g.args[i].type;
        hash = hash * 31U + type.kind;
        if (type.record && type.record->item) {
            hash = hash * 31U + (uintptr_t)type.record / 8;
        } else if (type.kind == TYPE_PARAM) {
            hash = hash * 31U + (uintptr_t)type.parameter / 8;
        } else if (type.name) {
            for (const char *s = type.name; *s; ++s) {
                hash = hash * 31U + (unsigned char)*s;
            }
        }
    }
    return hash % CACHE_BUCKETS;
}

const Selection *known_solution(const Bound *goal) {
    const Trait *t = goal->trait;
    if (t->solutions) {
        for (const Solution *e = t->solutions[hash_goal(goal->args)]; e; e = e->next) {
            if (same_arguments(e->goal, goal->args)) {
                return &e->result;
            }
        }
    }
    return NULL;
}
static Selection solve(Arena *arena, const Bound *goal, size_t depth) {
    if (argument_types(goal->args) > TYPE_LIMIT) {
        return (Selection){.reason = GOAL_TOO_LARGE};
    }
    if (depth > DEPTH_LIMIT) {
        return (Selection){.reason = TOO_DEEP};
    }
    if (!inferred(goal->args)) {
        return (Selection){0};
    }
    Trait *trait = goal->trait;
    if (!trait->solutions) {
        trait->solutions = (Solution **)NEW(arena, Solution *, CACHE_BUCKETS);
        memset((void *)trait->solutions, 0, sizeof(*trait->solutions) * CACHE_BUCKETS);
    }
    Solution **head = &trait->solutions[hash_goal(goal->args)];
    const Selection *known = known_solution(goal);
    if (known) {
        return *known;
    }
    // The pending entry breaks recursive requirements before searching their bounds.
    Solution *e = NEW(arena, Solution, 1);
    *e = (Solution){.goal = fresh_arguments(arena, goal->args), .next = *head};
    memcpy(e->goal.args, goal->args.args, sizeof(Argument) * goal->args.count);
    *head = e;
    // A recursive Send or Sync proof holds if all its other requirements do.
    if (thread_trait(trait->lang)) {
        e->result = (Selection){.kind = BUILT_IN, .provisional = true};
    }
    e->result = search(arena, goal, depth);
    if (!depth) {
        e->result.provisional = false;
    }
    // A proof depending on an unfinished ancestor is not valid outside its search.
    if (e->result.provisional || e->result.reason == TOO_DEEP) {
        Solution **link = head;
        while (*link != e) {
            link = &(*link)->next;
        }
        *link = e->next;
    }
    return e->result;
}
Selection select_impl(Arena *arena, const Bound *goal) {
    return solve(arena, goal, 0);
}

bool record_copy(Type type) {
    if (is_closure(type)) {
        return false;
    }
    const Module *module = type.record->item->module;
    const Item *copy = module->scope->lang->items[LI_COPY];
    if (!copy || !copy->value.trait || copy->value.trait->generics.count != 1) {
        return false;
    }
    Trait *trait = copy->value.trait;
    Argument arg = {.type = type};
    Bound goal = {.trait = trait,
                  .args = {.params = trait->generics.params, .args = &arg, .count = 1}};
    return select_impl(module->syntax.arena, &goal).kind != MISSING;
}
bool builtin_overlap(const Implementation *impl) {
    const Bound *header = &impl->header;
    const Lang lang = header->trait->lang;
    const Type owner = header->args.args[0].type;
    Type other = owner;
    if (header->args.count == 2) {
        other = header->args.args[1].type;
    }
    if (owner.kind != TYPE_PARAM && other.kind != TYPE_PARAM && !same_type(owner, other)) {
        return false;
    }
    const Type sample = owner.kind != TYPE_PARAM   ? owner
                        : other.kind != TYPE_PARAM ? other
                                                   : primitive("i32");
    return provided(lang, sample);
}
const char *bound_name(Arena *arena, const Bound *bound) {
    return instance_name(arena, bound->trait->item->name, trait_arguments(bound));
}

bool check_requirement(Checker *c, const Node *n, const Bound *bound) {
    if (!inferred(bound->args)) {
        return false;
    }
    const Selection result = select_impl(c->arena, bound);
    if (result.kind != MISSING) {
        return true;
    }
    const Bound *cause = result.cause;
    const Bound *failed = cause ? cause : bound;
    const Type type = failed->args.args[0].type;
    const char *prefix = is_closure(type)
                             ? "a closure does not implement `"
                             : combine(c->arena, "`", type.name, "` does not implement `");
    Problem problem = {.span = span_of(n),
                       .after_inference = true,
                       .text = combine(c->arena, prefix, bound_name(c->arena, failed), "`")};
    if (result.exclusive) {
        const char *start = combine(c->arena, "a closure that uses `", result.exclusive->item->name,
                                    "` does not implement `");
        problem.text = combine(c->arena, start, bound_name(c->arena, failed),
                               "`: an operation of the effect changes what implements it");
    } else if (result.reason != NO_PROOF) {
        const char *start =
            combine(c->arena, result.reason == OPEN_FIELDS ? "whether `" : "finding whether `",
                    type.name, "` implements `");
        const char *reason = result.reason == TOO_DEEP ? "` follows more than 128 impls"
                             : result.reason == GOAL_TOO_LARGE
                                 ? "` asks it of one written with more than 65536 types"
                                 : "` is not known here: which fields it has, its arguments say";
        problem.text = combine(c->arena, start, bound_name(c->arena, failed), reason);
    } else if (thread_trait(failed->trait->lang) &&
               (type.kind == DYN_TYPE || type.kind == FUNCTION_TYPE)) {
        problem.text = combine(c->arena, problem.text, ", as it does not end with `+ ",
                               combine(c->arena, bound_name(c->arena, failed), "`", ""));
    }
    problem.more_notes = result.trace;
    problem.note_count = result.steps;
    if (bound->module && bound->at && bound->at->kind != N_TRAIT) {
        problem.note_file = &bound->module->syntax.file;
        if (bound->at->kind == N_EFFECT) {
            problem.note_span = token_of(bound->at, R_NAME)->span;
            problem.note = "threads share what implements this effect";
        } else {
            problem.note_span = span_of(bound->at);
            problem.note = "required by this bound";
        }
    }
    diagnose(c->syntax, problem);
    return false;
}
bool check_bounds(Checker *c, const Node *n, const Function *function, Generics args) {
    bool valid = true;
    for (size_t i = 0; i < args.count; ++i) {
        const Parameter *p = args.params[i];
        const Type type = args.args[i].type;
        if (type.kind == UNKNOWN || type.kind == UNBOUND_INT || type.kind == UNBOUND_FLOAT) {
            continue;
        }
        if (!(function->trait && !i) &&
            !accepts_argument(
                c, n->kind == N_CALL && !function->impl_count ? required(n, R_CALLEE) : n,
                function->name, p, type)) {
            valid = false;
        }
        for (const Bound *b = p->bounds; b; b = b->next) {
            if (b->inherited) {
                continue;
            }
            Bound needed = *b;
            needed.args = substitute_arguments(c->arena, args, b->args);
            if (!check_requirement(c, n, &needed)) {
                valid = false;
            }
        }
    }
    return valid;
}
