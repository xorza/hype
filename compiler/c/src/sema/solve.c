#include "dynamic.h"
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
    case LI_ORD:
        return integer;
    case LI_EQ:
        return number || type.kind == BOOLEAN;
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

static Bound *failure(Arena *arena, Generics args, size_t depth) {
    for (size_t i = 0; i < args.count; ++i) {
        const Parameter *p = args.params[i];
        for (const Bound *b = p->bounds; b; b = b->next) {
            Bound needed = *b;
            needed.args = substitute_arguments(arena, args, b->args);
            const Selection selected = solve(arena, &needed, depth + 1);
            if (selected.kind == MISSING) {
                Bound *why = NEW(arena, Bound, 1);
                *why = needed;
                return why;
            }
        }
    }
    return NULL;
}

static Selection search(Arena *arena, const Bound *goal, size_t depth) {
    const Type type = goal->args.args[0].type;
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
    Bound *cause = NULL;
    for (const Implementation *impl = goal->trait->impls; impl; impl = impl->next) {
        const Generics header = impl->header.args;
        const Type pattern = header.args[0].type;
        if (pattern.kind != TYPE_PARAM && pattern.kind != type.kind) {
            continue;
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
            cause = failure(arena, args, depth);
            if (!cause) {
                return (Selection){.kind = IMPLEMENTED, .impl = impl, .args = args};
            }
            cause->at = impl->header.at;
            cause->module = impl->module;
        }
    }
    return (Selection){.cause = cause};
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

static Selection solve(Arena *arena, const Bound *goal, size_t depth) {
    if (depth >= DEPTH_LIMIT || !inferred(goal->args)) {
        return (Selection){0};
    }
    Trait *trait = goal->trait;
    if (!trait->solutions) {
        trait->solutions = (Solution **)NEW(arena, Solution *, CACHE_BUCKETS);
        memset((void *)trait->solutions, 0, sizeof(*trait->solutions) * CACHE_BUCKETS);
    }
    Solution **head = &trait->solutions[hash_goal(goal->args)];
    for (const Solution *e = *head; e; e = e->next) {
        if (same_arguments(e->goal, goal->args)) {
            return e->result;
        }
    }
    // The pending entry breaks recursive requirements before searching their bounds.
    Solution *e = NEW(arena, Solution, 1);
    *e = (Solution){.goal = fresh_arguments(arena, goal->args), .next = *head};
    memcpy(e->goal.args, goal->args.args, sizeof(Argument) * goal->args.count);
    *head = e;
    e->result = search(arena, goal, depth);
    return e->result;
}
Selection select_impl(Arena *arena, const Bound *goal) {
    return solve(arena, goal, 0);
}

bool record_copy(Type type) {
    if (type.record->closure) {
        for (size_t i = 0; i < type.record->count; i++) {
            if (!copyable(type.record->members[i].type)) {
                return false;
            }
        }
        return true;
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
    Generics args = bound->args;
    assert(args.count);
    --args.count;
    ++args.args;
    ++args.params;
    return instance_name(arena, bound->trait->item->name, args);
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
    const char *prefix = combine(c->arena, "`", type.name, "` does not implement `");
    Problem problem = {.span = span_of(n),
                       .after_inference = true,
                       .text = combine(c->arena, prefix, bound_name(c->arena, failed), "`")};
    if (bound->module && bound->at && bound->at->kind != N_TRAIT) {
        problem.note_file = &bound->module->syntax.file;
        problem.note_span = span_of(bound->at);
        problem.note = "required by this bound";
        if (cause && cause->module && cause->at) {
            Note *extra = NEW(c->arena, Note, 1);
            *extra =
                (Note){&cause->module->syntax.file, span_of(cause->at), "required by this impl"};
            problem.more_notes = extra;
            problem.note_count = 1;
        }
    }
    diagnose(c->syntax, problem);
    return false;
}
bool check_bounds(Checker *c, const Node *n, Generics args) {
    bool valid = true;
    for (size_t i = 0; i < args.count; ++i) {
        const Parameter *p = args.params[i];
        const Type type = args.args[i].type;
        if (type.kind == UNKNOWN || type.kind == UNBOUND_INT || type.kind == UNBOUND_FLOAT) {
            continue;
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
