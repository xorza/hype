#include "solve.h"
#include "base/arena.h"
#include "dynamic.h"
#include "instance.h"
#include "layout.h"
#include "never.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "stated.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type.h"
#include "unify.h"
#include "variance.h"
#include <assert.h>
#include <string.h>

enum { CACHE_BUCKETS = 127 };
struct Solution {
    Trait *trait;
    Generics goal;
    Selection result;
    Solution *next, *held_before;
};
bool provided(Lang lang, Type type) {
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
    case LI_NOT:
        return integer || type.kind == BOOLEAN;
    case LI_BIT_AND:
    case LI_BIT_OR:
    case LI_BIT_XOR:
    case LI_SHL:
    case LI_SHR:
    case LI_BIT_AND_ASSIGN:
    case LI_BIT_OR_ASSIGN:
    case LI_BIT_XOR_ASSIGN:
    case LI_SHL_ASSIGN:
    case LI_SHR_ASSIGN:
    case LI_REM:
    case LI_REM_ASSIGN:
        return integer;
    case LI_ORD:
        return integer || type.kind == CHARACTER;
    case LI_EQ:
        return number || type.kind == BOOLEAN || type.kind == CHARACTER;
    case LI_NUMBER:
        return number;
    case LI_INTEGER:
        return integer;
    case LI_FLOAT:
        return type.kind == FLOAT;
    default:
        return false;
    }
}
bool builtin_trait(const Bound *goal) {
    const Type type = goal->args.args[0].type;
    const Lang lang = goal->trait->lang;
    if (lang == LI_COPY && type.kind != STRUCT_TYPE && type.kind != ENUM_TYPE) {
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
static bool given_to_type(Arena *arena, const Bound *bound);

static Selection prerequisite(Arena *arena, const Bound *goal, size_t depth) {
    Selection result = solve(arena, goal, depth + 1);
    if (result.kind == MISSING && !result.cause) {
        Bound *why = NEW(arena, Bound, 1);
        *why = *goal;
        result.cause = why;
    }
    return result;
}

// [`prerequisite`], and that the type has each associated type that the bound states as that.
static Selection required_of(Arena *arena, const Bound *need, size_t depth) {
    const Selection result = prerequisite(arena, need, depth);
    if (result.kind == MISSING || !need->stated.count) {
        return result;
    }
    const StatedOther found = stated_other(arena, need);
    if (!found.name) {
        return result;
    }
    StatedOther *other = NEW(arena, StatedOther, 1);
    *other = found;
    Bound *cause = NEW(arena, Bound, 1);
    *cause = *need;
    return (Selection){.reason = STATES_OTHER, .cause = cause, .other = other};
}

static Selection explain(Arena *arena, Selection result, Note note) {
    enum { TOLD_MAX = 8 };
    const size_t held = result.steps < TOLD_MAX ? result.steps : TOLD_MAX - 1;
    Note *trace = NEW(arena, Note, held + 1);
    trace[0] = note;
    if (held) {
        memcpy(trace + 1, result.trace, held * sizeof(*trace));
    }
    result.trace = trace;
    result.steps = held + 1;
    return result;
}
// Whether `impl` is for every type that its parameter `p` stands for, as `impl<T: Number> Show for
// T`: that of the argument at `nth` of its header, `Self` at 0.
static bool for_every(const Implementation *impl, size_t nth, const Parameter *p) {
    return parameter_if_any(impl->header.args.args[nth].type) == p;
}
// Whether `impl` is for every type that has a trait marked `@sealed`, and nothing gives `type` that
// one: the impl is then for other types, as no program can give it. So is its argument at `nth`:
// `impl<T: Number> Mul<T> for V<T>` takes no `V` as its operand.
bool shut_out(Arena *arena, const Implementation *impl, size_t nth, Type type) {
    if (type.kind == TYPE_PARAM || type.kind == INFER_TYPE || unbound_number(type) ||
        type.kind == UNKNOWN) {
        return false;
    }
    for (size_t i = 0; i < impl->generics.count; ++i) {
        const Parameter *p = impl->generics.params[i];
        for (const Bound *b = for_every(impl, nth, p) ? p->bounds : NULL; b; b = b->next) {
            Argument self = {.type = type};
            const Bound given = {.trait = b->trait,
                                 .args = {.params = b->args.params, .args = &self, .count = 1}};
            if (b->trait->sealed && !given_to_type(arena, &given)) {
                return true;
            }
        }
    }
    return false;
}
static Selection requirements(Arena *arena, const Implementation *impl, const Bound *goal,
                              Generics args, size_t depth) {
    // The impls of a sealed trait are all it has, so which of their bounds is missing says more.
    const bool open = !goal->trait->sealed;
    if (open && shut_out(arena, impl, 0, goal->args.args[0].type)) {
        return (Selection){0};
    }
    for (size_t i = 0; i < args.count; ++i) {
        const Parameter *p = args.params[i];
        const Type actual = args.args[i].type;
        if (!p->must_close && must_close(actual)) {
            return explain(arena, (Selection){.reason = CLOSE_ARGUMENT},
                           (Note){.file = &impl->module->syntax->file,
                                  .span = span_of(impl->header.at),
                                  .text = "required by this impl"});
        }
    }
    bool provisional = false;
    for (size_t i = 0; i < args.count; ++i) {
        for (const Bound *b = args.params[i]->bounds; b; b = b->next) {
            // What the trait of another bound builds on is held to with that one.
            if (b->inherited) {
                continue;
            }
            const Bound needed = asked_by(arena, b, args);
            Selection selected = required_of(arena, &needed, depth);
            provisional = provisional || selected.provisional;
            if (selected.kind == MISSING) {
                // A parameter whose bounds do not give it that one is told of by what was asked.
                if (open && b->trait->sealed && for_every(impl, 0, args.params[i])) {
                    return (Selection){0};
                }
                if (impl->header.at) {
                    selected = explain(arena, selected,
                                       (Note){.file = &impl->module->syntax->file,
                                              .span = span_of(impl->header.at),
                                              .text = "required by this impl"});
                }
                return selected;
            }
        }
    }
    return (Selection){.kind = IMPLEMENTED, .impl = impl, .args = args, .provisional = provisional};
}
bool thread_trait(Lang lang) {
    return lang == LI_SEND || lang == LI_SYNC;
}
Bound thread_goal(Arena *arena, const Checked *checked, Lang lang, Type type) {
    const Item *item = checked->lang.items[lang];
    if (!item || item->value.trait->generics.count != 1) {
        return (Bound){0};
    }
    Trait *trait = item->value.trait;
    Generics g = fresh_arguments(arena, trait->generics);
    g.args[0].type = type;
    return (Bound){.trait = trait, .args = g};
}
static Selection held_type(Arena *arena, const Checked *checked, Lang which, Type type,
                           size_t depth) {
    if (type.kind == UNKNOWN) {
        return (Selection){.kind = BUILT_IN};
    }
    const Bound goal = thread_goal(arena, checked, which, type);
    if (!goal.trait) {
        return (Selection){.kind = BUILT_IN};
    }
    return prerequisite(arena, &goal, depth);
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
    case EXTERN_FUNCTION:
        break;
    case SHARED_REF:
        return held_type(arena, checked, LI_SYNC, *element_of(type), depth);
    case MUT_REF:
    case ARRAY_TYPE:
    case SLICE_TYPE:
        return held_type(arena, checked, which, *element_of(type), depth);
    case STRUCT_TYPE:
    case ENUM_TYPE:
    case TUPLE_TYPE: {
        const Record *r = record_if_any(type);
        if (r->derived && depends_on_arguments(type) && !type.open) {
            return (Selection){.reason = OPEN_FIELDS};
        }
        // Two threads that share one may write it at once.
        if (which == LI_SYNC && is_lang(type, LI_UNSAFE_CELL)) {
            return (Selection){0};
        }
        // The search has a limit of its own, so it goes through the fields as they are declared.
        const bool declared = r->item && !r->derived && !r->closure;
        const Record *fields = declared ? r->item->value.record : record_of(type);
        bool provisional = false;
        for (size_t i = 0; i < fields->count; i++) {
            const Member *field = &fields->members[i];
            // What is passed for an effect is so, whatever its type.
            if (field->capture && field->capture->effect) {
                continue;
            }
            const Type held = declared ? substitute(arena, r->generics, field->type) : field->type;
            Selection failed = held_type(arena, checked, which, held, depth);
            if (failed.kind == MISSING) {
                if (field->capture && r->closure) {
                    failed = explain(arena, failed,
                                     (Note){.file = &r->closure->module->syntax->file,
                                            .span = r->closure->node->first->span,
                                            .text = COMBINE(arena, "this closure captures `",
                                                            field->name, "`")});
                } else if (field->declaration && r->item) {
                    failed = explain(arena, failed,
                                     (Note){.file = &r->item->module->syntax->file,
                                            .span = span_of(required(field->declaration, R_NAME)),
                                            .text = "held by this field"});
                }
                return failed;
            }
            provisional = provisional || failed.provisional;
        }
        return (Selection){.kind = BUILT_IN, .provisional = provisional};
    }
    case DYN_TYPE:
    case FUNCTION_TYPE:
        if (type.kind == DYN_TYPE && is_effect(object_bound(type)->trait)) {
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

// Whether each parameter that is not `@unsized` stands for a type with a size.
static bool sized_arguments(Generics args) {
    for (size_t i = 0; i < args.count; ++i) {
        if (!args.params[i]->unsized && unsized(args.args[i].type)) {
            return false;
        }
    }
    return true;
}
// Takes `impl` for the match where its header is `goal`, and where one was found before, where a
// bound of that one never holds and none of its own: of two whose headers fit, the other is the
// one.
static void match_header(Arena *arena, const Implementation *impl, const Bound *goal,
                         ImplMatch *match) {
    const Generics header = impl->header.args;
    Generics args = fresh_arguments(arena, impl->generics);
    infer_arguments(args, header, goal->args);
    if (!inferred(args) || !sized_arguments(args) ||
        !same_arguments(substitute_arguments(arena, args, header), goal->args)) {
        return;
    }
    if (!match->impl || (never_given(arena->memory, match->impl, goal->args) &&
                         !never_given(arena->memory, impl, goal->args))) {
        match->impl = impl;
        match->args = args;
    }
}
ImplMatch matching_impl(Arena *arena, const Bound *goal) {
    const Type type = goal->args.args[0].type;
    ImplMatch match = {0};
    for (const Implementation *impl = goal->trait->impls; impl; impl = impl->next) {
        const Type pattern = impl->header.args.args[0].type;
        if (impl->header.args.count == goal->args.count && pattern.kind != TYPE_PARAM &&
            pattern.kind == type.kind && !differing_records(pattern, type)) {
            match.explicit_impl = match.explicit_impl || record_if_any(type);
            match_header(arena, impl, goal, &match);
        }
    }
    // Those for every type come after the ones of its kind.
    for (const Implementation *impl = goal->trait->impls; impl; impl = impl->next) {
        if (impl->header.args.count == goal->args.count &&
            impl->header.args.args[0].type.kind == TYPE_PARAM) {
            match_header(arena, impl, goal, &match);
        }
    }
    return match;
}

static Selection copied_part(Arena *arena, const Bound *goal, Type part, size_t depth) {
    if (part.kind == UNKNOWN) {
        return (Selection){.kind = BUILT_IN};
    }
    const Bound needed = goal_for(arena, goal->trait, part);
    return prerequisite(arena, &needed, depth);
}
// A tuple and an array are copied where all they hold is.
static Selection copied_parts(Arena *arena, const Bound *goal, size_t depth) {
    const Type type = goal->args.args[0].type;
    if (type.kind == ARRAY_TYPE) {
        return copied_part(arena, goal, *element_of(type), depth);
    }
    Selection result = {.kind = BUILT_IN};
    const Record *r = record_of(type);
    for (size_t i = 0; i < r->count && result.kind != MISSING; ++i) {
        const Selection part = copied_part(arena, goal, r->members[i].type, depth);
        const bool provisional = result.provisional || part.provisional;
        result =
            part.kind == MISSING ? part : (Selection){.kind = BUILT_IN, .provisional = provisional};
    }
    return result;
}

static Selection search(Arena *arena, const Bound *goal, size_t depth) {
    const Type type = goal->args.args[0].type;
    if (goal->trait->lang == LI_COPY && (type.kind == TUPLE_TYPE || type.kind == ARRAY_TYPE)) {
        return copied_parts(arena, goal, depth);
    }
    if (type.kind == DYN_TYPE && object_supertrait(type, goal)) {
        return (Selection){.kind = ASSUMED};
    }
    if (type.kind == TYPE_PARAM) {
        for (const Bound *b = type_parameter(type)->bounds; b; b = b->next) {
            if (b->trait == goal->trait && same_arguments(b->args, goal->args)) {
                return (Selection){.kind = ASSUMED};
            }
        }
    }
    if (builtin_trait(goal)) {
        Selection result = {.kind = BUILT_IN};
        if (goal->trait->lang != LI_COPY) {
            for (const Bound *b = goal->trait->supers; b; b = b->next) {
                if (b->inherited) {
                    continue;
                }
                const Bound needed = asked_by(arena, b, goal->args);
                const Selection selected = required_of(arena, &needed, depth);
                if (selected.kind == MISSING) {
                    return selected;
                }
                result.provisional |= selected.provisional;
            }
        }
        return result;
    }
    const ImplMatch match = matching_impl(arena, goal);
    if (match.impl) {
        return requirements(arena, match.impl, goal, match.args, depth);
    }
    if (thread_trait(goal->trait->lang) && !match.explicit_impl) {
        return structural(arena, goal, depth);
    }
    return (Selection){0};
}

static size_t hash_goal(Generics g) {
    size_t hash = 0;
    for (size_t i = 0; i < g.count; ++i) {
        const Type type = g.args[i].type;
        const Record *const record = record_if_any(type);
        const Parameter *const parameter = parameter_if_any(type);
        hash = hash * 31U + type.kind;
        if (record && record->item) {
            hash = hash * 31U + (uintptr_t)record / 8;
        } else if (type.kind == TYPE_PARAM) {
            hash = hash * 31U + (uintptr_t)parameter / 8;
        } else if (type.name) {
            for (const char *s = type.name; *s; ++s) {
                hash = hash * 31U + (unsigned char)*s;
            }
        }
    }
    return hash % CACHE_BUCKETS;
}

static const Selection *known_solution(const Bound *goal) {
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
static void forget(const Solution *e) {
    Solution **link = &e->trait->solutions[hash_goal(e->goal)];
    while (*link != e) {
        link = &(*link)->next;
    }
    *link = e->next;
}
static Selection solve(Arena *arena, const Bound *goal, size_t depth) {
    if (oversized_list(argument_types(goal->args))) {
        return (Selection){.reason = GOAL_TOO_LARGE};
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
    if (known && (!depth || known->kind != MISSING || !known->provisional)) {
        return *known;
    }
    if (depth > SOLVE_DEPTH_MAX) {
        return (Selection){.reason = TOO_DEEP};
    }
    if (known) {
        return search(arena, goal, depth);
    }
    // The pending entry breaks recursive requirements before searching their bounds.
    Solution *e = NEW(arena, Solution, 1);
    *e = (Solution){.trait = trait, .goal = fresh_arguments(arena, goal->args), .next = *head};
    memcpy(e->goal.args, goal->args.args, sizeof(Argument) * goal->args.count);
    *head = e;
    // A recursive proof of what the language gives holds if all its other requirements do: of Send
    // and Sync, and of a trait that an impl for every number asks for and the trait builds on.
    e->result.provisional = true;
    if (thread_trait(trait->lang) || (trait->lang != LI_COPY && builtin_trait(goal))) {
        e->result = (Selection){.kind = BUILT_IN, .provisional = true};
    }
    Proofs *proofs = &trait->checked->proofs;
    Solution *const before = proofs->held;
    ++proofs->open;
    e->result = search(arena, goal, depth);
    --proofs->open;
    const Selection result = e->result;
    if (result.kind == MISSING) {
        // What was found on the way may rest on it.
        for (; proofs->held != before; proofs->held = proofs->held->held_before) {
            forget(proofs->held);
        }
        if (result.reason == TOO_DEEP || (proofs->open && result.provisional)) {
            forget(e);
        }
    } else if (result.provisional) {
        // It rests on a goal that is still open. Kept meanwhile, so that no other way to it in this
        // search proves it again.
        e->held_before = proofs->held;
        proofs->held = e;
    }
    if (!proofs->open) {
        e->result.provisional = false;
        for (; proofs->held; proofs->held = proofs->held->held_before) {
            proofs->held->result.provisional = false;
        }
    }
    return result;
}
Selection select_impl(Arena *arena, const Bound *goal) {
    return solve(arena, goal, 0);
}
Selection select_bound(Arena *arena, const Bound *need) {
    return need->stated.count ? required_of(arena, need, 0) : select_impl(arena, need);
}

static Selection select_copy(Type type) {
    if (is_closure(type)) {
        return (Selection){.kind = MISSING};
    }
    const Module *module = named_record(type)->item->module;
    const Item *copy = module->scope->lang->items[LI_COPY];
    if (!copy || !copy->value.trait || copy->value.trait->generics.count != 1) {
        return (Selection){.kind = MISSING};
    }
    Trait *trait = copy->value.trait;
    Argument arg = {.type = type};
    Bound goal = {.trait = trait,
                  .args = {.params = trait->generics.params, .args = &arg, .count = 1}};
    return select_impl(module->syntax->arena, &goal);
}
bool record_copy(Type type) {
    return select_copy(type).kind != MISSING;
}
bool never_copied(Type type) {
    if (!record_if_any(type) || type.kind == TUPLE_TYPE) {
        return false;
    }
    const Selection found = select_copy(type);
    return found.kind == MISSING && !found.cause;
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
// Whether something gives the trait of `bound` to its type, by whatever arguments beside it.
static bool given_to_type(Arena *arena, const Bound *bound) {
    Generics self = bound->args;
    self.count = 1;
    const Type type = self.args[0].type;
    if (type.kind == TYPE_PARAM) {
        for (const Bound *b = type_parameter(type)->bounds; b; b = b->next) {
            if (b->trait == bound->trait) {
                return true;
            }
        }
    }
    if (provided(bound->trait->lang, type)) {
        return true;
    }
    for (const Implementation *impl = bound->trait->impls; impl; impl = impl->next) {
        Generics header = impl->header.args;
        header.count = 1;
        const Generics args = fresh_arguments(arena, impl->generics);
        infer_arguments(args, header, self);
        if (same_type(substitute(arena, args, header.args[0].type), type) &&
            !shut_out(arena, impl, 0, type)) {
            return true;
        }
    }
    return false;
}
// Whether something may meet `bound`: an impl is for its type, whatever that impl asks in turn and
// the arguments that are not known yet turn out to be, or the language gives the trait itself.
bool bound_may_hold(Arena *arena, const Bound *bound) {
    const Lang lang = bound->trait->lang;
    Generics self = bound->args;
    self.count = 1;
    if (open_arguments(self) || self.args[0].type.kind == DYN_TYPE || lang == LI_COPY ||
        thread_trait(lang)) {
        return true;
    }
    if (open_arguments(bound->args)) {
        return given_to_type(arena, bound);
    }
    const Selection found = select_impl(arena, bound);
    return found.kind == MISSING ? found.cause != NULL
                                 : select_bound(arena, bound).reason != STATES_OTHER;
}
// Whether `bound` states an associated type as one of the parameters beside it.
bool states_parameter(const Bound *bound) {
    for (size_t i = 0; i < bound->stated.count; ++i) {
        if (parameter_if_any(bound->stated.args[i].type)) {
            return true;
        }
    }
    return false;
}
// Whether a bound of one of `g` states `p` as an associated type.
static bool stated_by_bound(Generics g, const Parameter *p) {
    for (size_t i = 0; i < g.count; ++i) {
        for (const Bound *b = g.params[i]->bounds; b; b = b->next) {
            for (size_t j = 0; j < b->stated.count; ++j) {
                if (parameter_if_any(b->stated.args[j].type) == p) {
                    return true;
                }
            }
        }
    }
    return false;
}
// Whether one of `args` is wrong that no bound of the others states: `T` of `<T, I: Iterator<Item =
// T>>` is where `I` is no `Iterator`, which nothing tells but the bound.
bool wrong_argument(Generics args) {
    for (size_t i = 0; i < args.count; ++i) {
        const Generics one = {.params = args.params + i, .args = args.args + i, .count = 1};
        if (error_among(one, 0) &&
            !(args.args[i].type.kind == UNKNOWN && stated_by_bound(args, args.params[i]))) {
            return true;
        }
    }
    return false;
}

Bound goal_for(Arena *arena, Trait *trait, Type owner) {
    Generics args = fresh_arguments(arena, trait->generics);
    args.args[0].type = owner;
    return (Bound){.trait = trait, .args = args};
}

Type thread_type(Arena *arena, Type type, ThreadMarks marks) {
    if (marks != LOCAL_ONLY && type.kind != UNKNOWN) {
        type.threads = (uint8_t)marks;
        type.name =
            COMBINE(arena, type.name, (marks == CAN_SEND || marks == BOTH_MARKS) ? " + Send" : "",
                    (marks == CAN_SHARE || marks == BOTH_MARKS) ? " + Sync" : "");
    }
    return type;
}
