#include "same_regions.h"
#include "base/arena.h"
#include "loans.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/associated.h"
#include "sema/types/associated_regions.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/regions.h"
#include "sema/types/solve.h"
#include "sema/types/stated.h"
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

typedef struct {
    size_t argument, position;
} Position;

typedef struct RegionJoin RegionJoin;
struct RegionJoin {
    const Instruction *at;
    Position left, right;
    // Whether `right` is one with constant data, and `left` says nothing.
    bool constant;
    RegionJoin *next;
};

typedef struct Class Class;
typedef struct Part Part;
struct Part {
    Class *value;
    Part *next;
};
struct Class {
    Class *parent;
    size_t size, id;
    Position root;
    const Bound *any;
    Part *parts;
    bool at_impl, constant;
    Class *next;
};
typedef struct {
    Class **items;
    size_t count;
} ArgumentRegions;
typedef struct {
    Generics args;
    ArgumentRegions *regions;
} Environment;
typedef enum { REQUIRED, ASSOCIATED, ERASED } Requirement;
typedef struct Goal Goal;
struct Goal {
    Bound bound;
    Environment env;
    Requirement use;
    Goal *next, *pending;
};
typedef struct Composite Composite;
struct Composite {
    const Parameter *parameter;
    Type type;
    size_t position;
    Class *group;
    Composite *next;
};
typedef struct {
    Arena *arena, *scratch;
    Composite *groups;
    size_t count;
    Goal *known, *pending;
    Class *first, **tail;
    size_t remaining;
} Classes;

// A cyclic bound can keep manufacturing new types. After the same limit as
// in Hype, all remaining positions must be treated as one.
enum { GOALS_MAX = 1024 };

static Class *add(Classes *c) {
    Class *p = NEW(c->scratch, Class, 1);
    *p = (Class){.size = 1, .id = c->count++, .root = {.argument = SIZE_MAX}};
    *c->tail = p;
    c->tail = &p->next;
    return p;
}

static Class *leader(Class *p) {
    while (p->parent) {
        if (p->parent->parent) {
            p->parent = p->parent->parent;
        }
        p = p->parent;
    }
    return p;
}

static bool merge(Class *a, Class *b) {
    if (!a || !b) {
        return false;
    }
    a = leader(a);
    b = leader(b);
    if (a == b) {
        return false;
    }
    if (a->size < b->size) {
        Class *swap = a;
        a = b;
        b = swap;
    }
    b->parent = a;
    a->size += b->size;
    a->constant = a->constant || b->constant;
    if (a->root.argument == SIZE_MAX) {
        a->root = b->root;
    }
    return true;
}

static Environment environment(Classes *c, Generics args) {
    ArgumentRegions *regions = NEW(c->scratch, ArgumentRegions, args.count);
    for (size_t i = 0; i < args.count; ++i) {
        const size_t count = region_count(args.args[i].type);
        Class **items = (Class **)NEW(c->scratch, Class *, count);
        for (size_t j = 0; j < count; ++j) {
            items[j] = NULL;
        }
        regions[i] = (ArgumentRegions){.items = items, .count = count};
    }
    return (Environment){.args = args, .regions = regions};
}

static Environment roots(Classes *c, Generics args) {
    Environment env = environment(c, args);
    for (size_t i = 0; i < args.count; ++i) {
        const size_t count = env.regions[i].count;
        for (size_t j = 0; j < count; ++j) {
            Class *p = add(c);
            p->root = (Position){.argument = i, .position = j};
            env.regions[i].items[j] = p;
        }
    }
    return env;
}

static void include_part(Arena *scratch, Part **set, Class *p) {
    while (*set && (*set)->value->id < p->id) {
        set = &(*set)->next;
    }
    if (!*set || (*set)->value != p) {
        Part *part = NEW(scratch, Part, 1);
        *part = (Part){.value = p, .next = *set};
        *set = part;
    }
}

static bool same_parts(const Part *a, const Part *b) {
    while (a && b && a->value == b->value) {
        a = a->next;
        b = b->next;
    }
    return !a && !b;
}

static Class *every(Classes *c, SourceRegion source, Part *parts) {
    if (parts && !parts->next) {
        return parts->value;
    }
    for (const Composite *p = c->groups; p; p = p->next) {
        if (p->parameter == source.parameter && p->position == source.position &&
            same_type(p->type, source.associated) && same_parts(p->group->parts, parts)) {
            return p->group;
        }
    }
    Class *group = add(c);
    group->parts = parts;
    group->constant = !parts;
    Composite *e = NEW(c->scratch, Composite, 1);
    *e = (Composite){.parameter = source.parameter,
                     .type = source.associated,
                     .position = source.position,
                     .group = group,
                     .next = c->groups};
    c->groups = e;
    return group;
}

static Class *from_region(Classes *c, Environment env, SourceRegion source, Goal *goal) {
    if (!source.parameter) {
        if (goal->use == ERASED) {
            return NULL;
        }
        Class *p = add(c);
        p->any = &goal->bound;
        p->at_impl = goal->use == ASSOCIATED;
        return p;
    }
    SourceRegion found = mapped_region(c->scratch, source, env.args);
    Part *parts = NULL;
    for (const SourceRegion *p = &found; p; p = p->next) {
        if (!p->parameter) {
            return every(c, source, NULL);
        }
        const size_t slot = p->parameter->index;
        if (slot >= env.args.count || env.args.params[slot] != p->parameter ||
            p->position >= env.regions[slot].count) {
            continue;
        }
        Class *part = env.regions[slot].items[p->position];
        if (!found.next) {
            return part;
        }
        if (!part) {
            continue;
        }
        if (part->parts) {
            for (const Part *q = part->parts; q; q = q->next) {
                include_part(c->scratch, &parts, q->value);
            }
        } else {
            include_part(c->scratch, &parts, part);
        }
    }
    return every(c, source, parts);
}

static bool same_request(const Goal *a, const Goal *b) {
    if (a->use != b->use || a->bound.trait != b->bound.trait ||
        !same_arguments(a->env.args, b->env.args)) {
        return false;
    }
    for (size_t i = 0; i < a->env.args.count; ++i) {
        const size_t count = a->env.regions[i].count;
        for (size_t j = 0; j < count; ++j) {
            const Class *x = a->env.regions[i].items[j], *y = b->env.regions[i].items[j];
            if (x != y && !(x && y && x->any == &a->bound && y->any == &b->bound)) {
                return false;
            }
        }
    }
    return true;
}

static void enqueue_goal(Classes *c, Goal *goal) {
    for (const Goal *other = c->known; other; other = other->next) {
        if (same_request(goal, other)) {
            return;
        }
    }
    goal->next = c->known;
    c->known = goal;
    goal->pending = c->pending;
    c->pending = goal;
}

static Goal *instantiate(Classes *c, Environment env, const Bound *bound, Requirement use,
                         Type associated) {
    Generics args = fresh_arguments(c->arena, bound->args);
    for (size_t i = 0; i < args.count; ++i) {
        const Argument a = bound->args.args[i];
        if (!i && associated.kind != UNKNOWN) {
            args.args[i].type = associated;
        } else if (a.symbol && argument_for(env.args, a.symbol)) {
            args.args[i] = *argument_for(env.args, a.symbol);
        } else {
            args.args[i] = a;
            args.args[i].type = substitute(c->arena, env.args, a.type);
        }
    }
    Goal *goal = NEW(c->scratch, Goal, 1);
    *goal = (Goal){.bound = *bound, .env = environment(c, args), .use = use};
    goal->bound.args = args;
    for (size_t i = 0; i < args.count; ++i) {
        const Type type = args.args[i].type;
        const size_t count = goal->env.regions[i].count;
        for (size_t j = 0; j < count; ++j) {
            const SourceRegion source = declared_region(bound->args.args[i].type, type, j);
            goal->env.regions[i].items[j] =
                !i && associated.kind != UNKNOWN ? add(c) : from_region(c, env, source, goal);
        }
    }
    return goal;
}

static void join_items(Classes *c, Generics stated, const ArgumentRegions *regions, Goal *of) {
    const Item *item = of->bound.trait->item;
    for (size_t i = 0; i < stated.count; ++i) {
        for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
            if (n != stated.params[i]->node) {
                continue;
            }
            const Type own = project_type(of->bound.trait->generics.params[0]->bounds,
                                          stated.params[i]->name, n);
            for (size_t j = 0; j < regions[i].count; ++j) {
                const SourceRegion source = {.parameter = type_parameter(own),
                                             .position = j,
                                             .associated = stated.args[i].type};
                (void)merge(regions[i].items[j], from_region(c, of->env, source, of));
            }
        }
    }
}
// Joins the regions of the types `stated` with those that the type which `of` asks its trait of has
// there, by the trait or by one that it builds on.
static void join_stated(Classes *c, Generics stated, const ArgumentRegions *regions, Goal *of) {
    if (!stated.count) {
        return;
    }
    join_items(c, stated, regions, of);
    for (const Bound *s = of->bound.trait->supers; s; s = s->next) {
        join_items(c, stated, regions, instantiate(c, of->env, s, of->use, (Type){0}));
    }
}
static void join_bound(Classes *c, Environment env, const Bound *bound, Goal *of) {
    const Generics stated = asked_by(c->arena, bound, env.args).stated;
    const Environment types = environment(c, stated);
    for (size_t i = 0; i < stated.count; ++i) {
        for (size_t j = 0; j < types.regions[i].count; ++j) {
            const SourceRegion source =
                declared_region(bound->stated.args[i].type, stated.args[i].type, j);
            types.regions[i].items[j] = from_region(c, env, source, of);
        }
    }
    join_stated(c, stated, types.regions, of);
}

static void requests(Classes *c, Environment env, const Bound *bounds, Requirement use) {
    for (const Bound *b = bounds; b; b = b->next) {
        if (!b->inherited) {
            Goal *goal = instantiate(c, env, b, use, (Type){0});
            join_bound(c, env, b, goal);
            enqueue_goal(c, goal);
        }
    }
}
static void parameter_goals(Classes *c, Environment env, Requirement use) {
    for (size_t i = 0; i < env.args.count; ++i) {
        requests(c, env, env.args.params[i]->bounds, use);
    }
}

static void match_header(Classes *c, const Goal *goal, Selection found) {
    const Implementation *impl = found.impl;
    const Generics header = impl->header.args;
    Environment inner = environment(c, found.args);
    for (size_t i = 0; i < header.count; ++i) {
        const Type given = goal->env.args.args[i].type;
        const size_t count = goal->env.regions[i].count;
        for (size_t j = 0; j < count; ++j) {
            const SourceRegion of = declared_region(header.args[i].type, given, j);
            if (!of.parameter) {
                continue;
            }
            const size_t index = of.parameter->index;
            if (index >= inner.args.count || of.position >= inner.regions[index].count) {
                continue;
            }
            Class **slot = &inner.regions[index].items[of.position];
            Class *here = goal->env.regions[i].items[j];
            if (*slot) {
                (void)merge(*slot, here);
            } else {
                *slot = here;
            }
        }
    }
    parameter_goals(c, inner, goal->use);
    requests(c, goal->env, goal->bound.trait->supers, goal->use);
    for (size_t i = 1; i < goal->env.args.count; ++i) {
        requests(c, goal->env, goal->env.args.params[i]->bounds, goal->use);
    }
    for (const Association *a = impl->associated; a; a = a->next) {
        requests(c, goal->env, a->declared_bounds, ASSOCIATED);
    }
}
static void dynamic_goal(Classes *c, const Goal *goal, Type type) {
    if (goal->use != ERASED) {
        const Bound *object = object_bound(type);
        Generics args = fresh_arguments(c->arena, object->trait->generics);
        args.args[0].type = type;
        for (size_t j = 1; j < args.count; ++j) {
            args.args[j] = object->args.args[j];
        }
        Goal *held = NEW(c->scratch, Goal, 1);
        *held = (Goal){.bound = *object, .env = environment(c, args), .use = ERASED};
        held->bound.args = args;
        const ArgumentRegions own = goal->env.regions[0];
        held->env.regions[0] = own;
        size_t offset = 1;
        for (size_t i = 1; i < args.count; ++i) {
            const size_t count = held->env.regions[i].count;
            held->env.regions[i].items = own.items + offset;
            offset += count;
        }
        enqueue_goal(c, held);
    }
    if (goal->use == ERASED) {
        requests(c, goal->env, goal->bound.trait->supers, ERASED);
    }
    for (const Goal *other = c->known; other; other = other->next) {
        if ((goal->use == ERASED) == (other->use == ERASED) ||
            other->bound.trait != goal->bound.trait ||
            !same_arguments(other->env.args, goal->env.args) ||
            other->env.regions[0].items[0] != goal->env.regions[0].items[0]) {
            continue;
        }
        for (size_t i = 1; i < goal->env.args.count; ++i) {
            const size_t count = goal->env.regions[i].count;
            for (size_t j = 0; j < count; ++j) {
                (void)merge(goal->env.regions[i].items[j], other->env.regions[i].items[j]);
            }
        }
    }
}

static const Bound *solve(Classes *c) {
    while (c->pending) {
        if (!c->remaining) {
            for (Class *p = c->first; p; p = p->next) {
                (void)merge(c->first, p);
            }
            break;
        }
        --c->remaining;
        const Goal *goal = c->pending;
        c->pending = goal->pending;
        bool held = false;
        for (size_t i = 0; i < goal->env.args.count; ++i) {
            if (goal->env.regions[i].count) {
                held = true;
                break;
            }
        }
        if (!held || !inferred(goal->env.args)) {
            continue;
        }
        const Type owner = goal->env.args.args[0].type;
        if (owner.kind == DYN_TYPE && object_supertrait(owner, &goal->bound)) {
            dynamic_goal(c, goal, owner);
        } else {
            const Selection found = select_impl(c->arena, &goal->bound);
            if (found.impl) {
                match_header(c, goal, found);
            }
        }
    }
    // An associated type may refer to several header arguments. They only
    // become equal if another use actually ties the associated type to one.
    bool changed = true;
    while (changed) {
        changed = false;
        for (Class *p = c->first; p; p = p->next) {
            if (p->parts && leader(p)->size > 1) {
                for (const Part *part = p->parts; part; part = part->next) {
                    if (merge(p, part->value)) {
                        changed = true;
                    }
                }
            }
        }
    }
    for (Class *p = c->first; p; p = p->next) {
        if (p->any && !p->at_impl && leader(p)->size > 1) {
            return p->any;
        }
    }
    return NULL;
}

static void report_narrow(Syntax *s, Span at, const Bound *narrow, const Bound *declared) {
    Arena *arena = s->arena;
    const char *name = bound_name(arena, narrow);
    const char *start = combine(arena, "`", narrow->args.args[0].type.name, "` implements `");
    Problem problem = {
        .span = at,
        .text = combine(
            arena, start, name,
            "` for one reference alone, and a bound that writes a reference asks it of any")};
    if (declared) {
        problem.note_file = &declared->module->syntax->file;
        problem.note_span = span_of(declared->at);
        problem.note = "required by this bound";
    }
    diagnose(s, problem);
}

static void hold_regions(Arena *arena, Arena *scratch, const Implementation *impl,
                         const Association *assoc) {
    for (const Bound *bound = assoc->declared_bounds; bound; bound = bound->next) {
        if (bound->inherited) {
            continue;
        }
        Classes classes = {.arena = arena, .scratch = scratch, .remaining = GOALS_MAX};
        classes.tail = &classes.first;
        const Environment env = roots(&classes, impl->header.args);
        Goal *goal = instantiate(&classes, env, bound, REQUIRED, assoc->given.type);
        join_bound(&classes, env, bound, goal);
        enqueue_goal(&classes, goal);
        const Bound *narrow = solve(&classes);
        if (narrow) {
            report_narrow(impl->module->syntax, token_of(assoc->node, R_NAME)->span, narrow, bound);
        }
    }
}
void check_associated_regions(const Checked *checked) {
    Arena *arena = checked->program->arena;
    Arena scratch = {.memory = arena->memory};
    for (const Implementation *impl = checked->blocks; impl; impl = impl->next_block) {
        for (const Association *a = impl->associated; a; a = a->next) {
            if (a->meets_bounds) {
                hold_regions(arena, &scratch, impl, a);
            }
        }
    }
    arena_clear(&scratch);
}

Contract body_contract(const Function *f) {
    if (!f->enclosing) {
        if (f->contract) {
            return *f->contract;
        }
        if (f->origin) {
            return (Contract){.declaration = f->origin, .arguments = f->generics};
        }
    }
    return (Contract){0};
}

typedef struct {
    Loans *loans;
    RegionJoin **tail;
} Plan;

static void record(Plan *plan, Classes *classes, Environment env, const Instruction *i) {
    const Bound *narrow = solve(classes);
    if (i && narrow) {
        report_narrow(plan->loans->syntax, span_of(i->at->node), narrow, NULL);
    }
    for (size_t arg = 0; arg < env.args.count; ++arg) {
        const size_t count = env.regions[arg].count;
        for (size_t pos = 0; pos < count; ++pos) {
            const Class *of = leader(env.regions[arg].items[pos]);
            if (of->constant || of->root.argument != arg || of->root.position != pos) {
                RegionJoin *join = NEW(classes->scratch, RegionJoin, 1);
                *join = (RegionJoin){.at = i,
                                     .left = of->root,
                                     .right = {.argument = arg, .position = pos},
                                     .constant = of->constant};
                *plan->tail = join;
                plan->tail = &join->next;
            }
        }
    }
}

static void plan_call(Plan *plan, Generics arguments, const Instruction *i) {
    bool constrained = false;
    for (size_t j = 0; j < arguments.count; ++j) {
        if (arguments.params[j]->bounds) {
            constrained = true;
            break;
        }
    }
    if (!constrained) {
        return;
    }
    Classes c = {
        .arena = plan->loans->arena, .scratch = plan->loans->scratch, .remaining = GOALS_MAX};
    c.tail = &c.first;
    const Environment env = roots(&c, arguments);
    parameter_goals(&c, env, REQUIRED);
    record(plan, &c, env, i);
}

static void plan_erasure(Plan *plan, const Instruction *i) {
    const Type type = i->at->type;
    const Type object = element_if_any(type) ? *element_of(type) : type;
    if (object.kind != DYN_TYPE || !element_if_any(i->args[0].type)) {
        return;
    }
    const Type owner = *element_of(i->args[0].type);
    if (!region_count(owner) && object_bound(object)->args.count == 1 &&
        !object_bound(object)->trait->supers) {
        return;
    }
    Classes c = {
        .arena = plan->loans->arena, .scratch = plan->loans->scratch, .remaining = GOALS_MAX};
    c.tail = &c.first;
    Bound need = *object_bound(object);
    need.args = fresh_arguments(c.arena, object_bound(object)->args);
    need.args.args[0].type = owner;
    for (size_t j = 1; j < need.args.count; ++j) {
        need.args.args[j] = object_bound(object)->args.args[j];
    }
    const Environment env = roots(&c, need.args);
    Goal goal = {.bound = need, .env = env, .use = REQUIRED};
    goal.bound.args = own_arguments(&need);
    goal.env.args = goal.bound.args;
    const size_t own = goal.env.args.count;
    const Generics stated = {.params = need.args.params + own,
                             .args = need.args.args + own,
                             .count = need.args.count - own};
    join_stated(&c, stated, env.regions + own, &goal);
    enqueue_goal(&c, &goal);
    record(plan, &c, env, i);
}

// A closure has the parameters of the function it is written in, which are held to their bounds
// there.
static bool made_record(const Instruction *i) {
    const Type type = i->at->type;
    return (type.kind == STRUCT_TYPE || type.kind == ENUM_TYPE) && !is_closure(type);
}

void plan_regions(Loans *loans) {
    Plan plan = {.loans = loans, .tail = &loans->joins};
    for (const BasicBlock *b = loans->function->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind == INVOKE && i->at->kind != CALL_FN) {
                const Function *f = i->data.call->callee;
                if (f->origin) {
                    plan_call(&plan, f->generics, i);
                }
            } else if (i->kind == ERASE_TYPE && i->args[0].slot != SIZE_MAX) {
                plan_erasure(&plan, i);
            } else if (i->kind == ASSEMBLE && i->dest != SIZE_MAX && made_record(i)) {
                plan_call(&plan, named_record(i->at->type)->generics, i);
            }
        }
    }
    const Contract contract = body_contract(loans->function);
    if (contract.declaration) {
        plan_call(&plan, contract.arguments, NULL);
    }
}

void join_call(Loans *loans, const Instruction *call, Lifetime **groups) {
    while (loans->joins && loans->joins->at == call) {
        const RegionJoin *join = loans->joins;
        Lifetime *left = &groups[join->left.argument][join->left.position];
        Lifetime *right = &groups[join->right.argument][join->right.position];
        relate(loans, join->constant ? &loans->constant : left, right, true, call);
        loans->joins = join->next;
    }
}

// The type's own region stands before those of its arguments.
static Lifetime *made_region(Loans *loans, const Instruction *i, Position p) {
    const Type type = i->at->type;
    size_t pos = p.position + (own_region(type) ? 1U : 0U);
    for (size_t j = 0; j < p.argument; ++j) {
        pos += region_count(named_record(type)->generics.args[j].type);
    }
    return place_lifetime(loans, i->dest, i->field, pos);
}

void join_made(Loans *loans, const Instruction *i) {
    while (loans->joins && loans->joins->at == i) {
        const RegionJoin *join = loans->joins;
        Lifetime *left = made_region(loans, i, join->left);
        Lifetime *right = made_region(loans, i, join->right);
        relate(loans, join->constant ? &loans->constant : left, right, true, i);
        loans->joins = join->next;
    }
}

static Lifetime *erased_region(Loans *loans, const Instruction *i, Position p) {
    if (!p.argument) {
        const size_t pos = p.position + (reference(i->args[0].type) ? 1U : 0U);
        return argument_lifetime(loans, i->args[0], pos);
    }
    const Type type = i->at->type;
    const Type object = element_if_any(type) ? *element_of(type) : type;
    size_t pos = p.position + (reference(type) ? 2U : 1U);
    for (size_t j = 1; j < p.argument; ++j) {
        pos += region_count(object_bound(object)->args.args[j].type);
    }
    return place_lifetime(loans, i->dest, i->field, pos);
}

void join_erasure(Loans *loans, const Instruction *i) {
    while (loans->joins && loans->joins->at == i) {
        const RegionJoin *join = loans->joins;
        Lifetime *left = erased_region(loans, i, join->left);
        Lifetime *right = erased_region(loans, i, join->right);
        relate(loans, join->constant ? &loans->constant : left, right, true, i);
        loans->joins = join->next;
    }
}
