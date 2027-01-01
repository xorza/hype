#include "uniformity.h"
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/marker.h"
#include "sema/resolve/marker_kind.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// For which threads a value is the same: those of a group, those of a subgroup, the four pixels of
// a square, by whose places the level of a texture is found, or none.
typedef enum { OF_GROUP, OF_SUBGROUP, OF_QUAD, DIFFERS } Level;

// The bit of `params` for who calls the function. Each parameter has one, and those from 62 on
// share theirs.
#define FLOW UINT64_C(0x8000000000000000)
enum { SHARED_BIT = 62 };

// For which threads a value is the same, where each thing that it is made of is the same for them.
typedef struct {
    Level level;
    // The first thing in the body by which it is not the same for a group.
    Span at;
    uint64_t params;
    // Whether it holds what the GPU gave, a `Thread` or what a pixel has of its corners, each of
    // whose fields has a level of its own, and where that is named.
    bool own;
    Span own_at;
} Spread;

static const Spread same = {.level = OF_GROUP};

// What a call of a function needs and leaves, by what its body says.
struct Uniformity {
    Spread result;
    // What each parameter that is a `&mut` refers to after it.
    Spread *written;
    // What has to be the same for a group, for a subgroup and for a quad.
    uint64_t asked[DIFFERS];
};

// Who comes to a place inside of a branch or a loop, and outside of it.
typedef struct Condition Condition;
struct Condition {
    Spread spread;
    size_t depth;
    Condition *outer;
};

// A loop around the place, and what its condition was found to be by the walk before, which goes
// through the loops of a body in the same order.
typedef struct Turns Turns;
struct Turns {
    Condition *condition;
    const Turns *outer;
};
typedef struct LoopFlow LoopFlow;
struct LoopFlow {
    Spread spread;
    LoopFlow *next;
};

struct BoundSpread {
    Spread spread;
    // The binding whose place it is another name for.
    Binding *names;
    // How many conditions stood around its declaration.
    size_t depth;
};

typedef struct {
    Checked *checked;
    Arena *arena;
    Function *function;
    Condition *condition;
    const Turns *turns;
    LoopFlow *loops, **next_loop;
    Spread result;
    uint64_t asked[DIFFERS];
    bool has_changed, telling;
} Walk;

typedef struct {
    bool flow, takes, gives;
    Level of_flow, of_takes, of_gives;
} UniformMark;

static uint64_t param_bit(size_t nth) {
    return (uint64_t)1 << (nth < SHARED_BIT ? nth : SHARED_BIT);
}
static Span first(Span a, Span b) {
    return a.start < b.start || (a.start == b.start && a.end <= b.end) ? a : b;
}
static bool same_span(Span a, Span b) {
    return a.start == b.start && a.end == b.end;
}
static Spread spread_of(Level level, Span at) {
    return level == OF_GROUP ? same : (Spread){.level = level, .at = at};
}
static Spread join(Spread a, Spread b) {
    Spread out = b.level > a.level ? b : a;
    if (a.level == b.level) {
        out.at = first(a.at, b.at);
    }
    out.params = a.params | b.params;
    out.own = a.own || b.own;
    out.own_at = a.own && b.own ? first(a.own_at, b.own_at) : a.own ? a.own_at : b.own_at;
    return out;
}
static bool same_spread(Spread a, Spread b) {
    return a.level == b.level && same_span(a.at, b.at) && a.params == b.params && a.own == b.own &&
           same_span(a.own_at, b.own_at);
}
static Spread without_own(Spread s) {
    s.own = false;
    s.own_at = same.own_at;
    return s;
}
// Without what is known of its fields: it differs where one of them may.
static Spread as_whole(Spread s) {
    if (!s.own) {
        return s;
    }
    Spread out = spread_of(DIFFERS, s.level == DIFFERS ? first(s.at, s.own_at) : s.own_at);
    out.params = s.params;
    return out;
}

static UniformMark mark_of(const Function *f) {
    UniformMark mark = {0};
    const Syntax *s = f->module->syntax;
    for (const Node *a = child_if_any(f->node, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(s, a) != MARK_UNIFORM) {
            continue;
        }
        // What is wrong with its form is told of, and a second says nothing.
        if (!says_uniform(s, a)) {
            return mark;
        }
        const Node *value = required(a, R_VALUE);
        for (const Node *arg = child_if_any(value, R_ARGS); arg; arg = arg->next) {
            const Text said = span_text(s, span_of(required(arg, R_VALUE)));
            const Level level = equals(said, "group")      ? OF_GROUP
                                : equals(said, "subgroup") ? OF_SUBGROUP
                                                           : OF_QUAD;
            const Text name = spelling(s, token_of(arg, R_NAME));
            if (equals(name, "flow")) {
                mark.flow = true;
                mark.of_flow = level;
            } else if (equals(name, "takes")) {
                mark.takes = true;
                mark.of_takes = level;
            } else {
                mark.gives = true;
                mark.of_gives = level;
            }
        }
        break;
    }
    return mark;
}
static void ask_by(uint64_t *asked, UniformMark mark) {
    if (mark.flow) {
        asked[mark.of_flow] |= FLOW;
    }
    if (mark.takes) {
        asked[mark.of_takes] |= FLOW - 1;
    }
}

static struct BoundSpread *bound_of(Walk *w, Binding *binding) {
    if (!binding->spread) {
        binding->spread = NEW(w->arena, struct BoundSpread, 1);
        *binding->spread = (struct BoundSpread){.spread = same};
    }
    return binding->spread;
}
static void widen(Walk *w, Binding *binding, Spread by) {
    struct BoundSpread *bound = bound_of(w, binding);
    const Spread spread = join(bound->spread, by);
    if (!same_spread(spread, bound->spread)) {
        bound->spread = spread;
        w->has_changed = true;
    }
}

// Who comes here of those that came to where `depth` conditions stood around.
static Spread under(const Walk *w, size_t depth) {
    Spread found = same;
    for (const Condition *c = w->condition; c && c->depth >= depth; c = c->outer) {
        found = join(found, c->spread);
    }
    return found;
}
// Has who leaves here be missing from where `condition` is the last one around.
static void leave(const Walk *w, Condition *condition) {
    condition->spread = join(condition->spread, under(w, condition->depth + 1));
}
static size_t depth_of(const Walk *w) {
    return w->condition->depth + 1;
}
static void give(Walk *w, Spread value) {
    const Spread result = join(join(w->result, value), under(w, 0));
    if (!same_spread(result, w->result)) {
        w->result = result;
        w->has_changed = true;
    }
}

static Spread walk(Walk *w, const Expr *e);

static Spread within(Walk *w, Spread spread, const Expr *e) {
    Condition inner = {.spread = spread, .depth = depth_of(w), .outer = w->condition};
    w->condition = &inner;
    const Spread value = walk(w, e);
    w->condition = inner.outer;
    return value;
}

static bool has_tail(const Expr *block, const Expr *last) {
    return last && !block->value.statements_only && last->kind != LET && last->kind != UNPACK &&
           last->kind != DEFER;
}
static const Expr *last_of(const Expr *block) {
    const Expr *last = block->first;
    while (last && last->next) {
        last = last->next;
    }
    return last;
}

// The binding in whose place the value of `e` is, or what it refers to.
static Binding *place_of(Walk *w, const Expr *e) {
    for (;;) {
        switch (e->kind) {
        case BINDING: {
            Binding *names = bound_of(w, e->value.binding)->names;
            return names ? names : e->value.binding;
        }
        case PROJECT:
        case INDEX:
        case DEREF:
        case TAKE:
        case BORROW:
            e = e->first;
            break;
        case BLOCK: {
            const Expr *last = last_of(e);
            if (!has_tail(e, last)) {
                return NULL;
            }
            e = last;
            break;
        }
        default:
            return NULL;
        }
    }
}

// Whether the GPU gives a value of `type`, whose fields have levels of their own in each body.
static bool is_given(Type type) {
    return is_lang(type, LI_GPU_THREAD) || is_lang(type, LI_GPU_SUBGROUP) ||
           is_lang(type, LI_GPU_PIXEL);
}
static bool has_fields(Type type) {
    return type.kind == STRUCT_TYPE || type.kind == TUPLE_TYPE;
}
// Whether the field `nth` of a `type`, of what the corners give a pixel, is as the first has it.
static bool is_flat(const Walk *w, Type type, size_t nth) {
    return w->function->started == S_FRAGMENT && type.kind == STRUCT_TYPE &&
           is_field_marked(type, nth, LI_GPU_FLAT);
}
// Whether a part of a `type` has a level of its own.
static bool holds_own(const Walk *w, Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    if (is_given(type)) {
        return true;
    }
    if (!has_fields(type)) {
        return false;
    }
    const Record *r = record_of(type);
    for (size_t i = 0; i < r->count; ++i) {
        if (is_flat(w, type, i) || holds_own(w, r->members[i].type)) {
            return true;
        }
    }
    return false;
}

// The field `nth` of a value of `type` that is `spread`, read at `at`.
static Spread field_of(const Walk *w, Spread spread, Type type, size_t nth, Span at) {
    if (!spread.own) {
        return spread;
    }
    Level level = DIFFERS;
    if (is_lang(type, LI_GPU_THREAD)) {
        // Its group's place among the groups.
        level = nth == 1 ? OF_GROUP : DIFFERS;
    } else if (is_lang(type, LI_GPU_SUBGROUP)) {
        // How many threads it has.
        level = nth == 0 ? OF_SUBGROUP : DIFFERS;
    } else if (is_lang(type, LI_GPU_PIXEL)) {
        // Whether its triangle is seen from the front.
        level = nth == 1 ? OF_QUAD : DIFFERS;
    } else if (is_flat(w, type, nth)) {
        // All four pixels are of one triangle.
        level = OF_QUAD;
    } else if (!has_fields(type) || holds_own(w, record_of(type)->members[nth].type)) {
        return spread;
    }
    return join(without_own(spread), spread_of(level, at));
}

// Has what `pattern` binds hold `spread`, or its part of it, of a value in the place `place`.
static void bind(Walk *w, const Expr *pattern, Spread spread, Binding *place) {
    switch (pattern->kind) {
    case LET:
    case BOUND: {
        Binding *binding = pattern->value.binding;
        struct BoundSpread *bound = bound_of(w, binding);
        bound->names = reference(resolve_type(w->arena, binding->type)) ? place : NULL;
        bound->depth = depth_of(w);
        widen(w, binding, spread);
        break;
    }
    case TUPLE:
    case STRUCT: {
        size_t nth = 0;
        for (const Expr *part = pattern->first; part; part = part->next) {
            bind(w, part, field_of(w, spread, pattern->type, nth++, spread.own_at), place);
        }
        break;
    }
    case DEREF:
    case VARIANT:
    case ALTERNATIVE:
        for (const Expr *part = pattern->first; part; part = part->next) {
            bind(w, part, spread, place);
        }
        break;
    default:
        break;
    }
}

static void assign(Walk *w, const Expr *e, Spread spread) {
    // What is behind an `Address` or in a `Group` differs as it is.
    Binding *binding = place_of(w, e);
    if (binding) {
        widen(w, binding, join(spread, under(w, bound_of(w, binding)->depth)));
    }
}

// What the call of `callee` in `f` runs: NULL for a trait's function of a type that only an
// instance knows.
static Function *runs(Arena *arena, const Function *f, Function *callee) {
    if (callee->trait) {
        for (size_t i = 0; i < callee->generics.count; ++i) {
            const Argument arg = callee->generics.args[i];
            for (size_t j = 0; j < f->generics.count; ++j) {
                if (arg.symbol || mentions_parameter(arg.type, f->generics.params[j])) {
                    return NULL;
                }
            }
        }
        callee = resolve_method(arena, callee);
    }
    return callee->origin ? callee->origin : callee;
}

// Has `spread`, and what the bits `more` stand for, be the same for `level`, for the call of
// `callee` that `e` is or is given to.
static void need(Walk *w, Spread spread, uint64_t more, const Expr *e, const Function *callee,
                 Level level) {
    // What is asked hangs on all that is found.
    if (!w->telling || (level <= OF_SUBGROUP && w->function->is_alone)) {
        return;
    }
    const Spread found = as_whole(spread);
    if (found.level <= level) {
        w->asked[level] |= spread.params | more;
        return;
    }
    Syntax *s = w->function->module->syntax;
    const Span at = span_of(e->node);
    const char *threads = level == OF_GROUP ? "group" : level == OF_SUBGROUP ? "subgroup" : "quad";
    const Problem problem = {
        .span = at,
        .text = COMBINE(s->arena, "`", (callee->origin ? callee->origin : callee)->name,
                        more ? "` is for all threads of a "
                             : "` takes what is the same for all threads of a ",
                        threads,
                        more ? ", and here they may differ in whether they come to it"
                             : ", and this may differ")};
    diagnose(s, same_span(found.at, at)
                    ? problem
                    : with_note(s->arena, problem,
                                note_at(s, found.at,
                                        found.level == OF_SUBGROUP
                                            ? "this may differ from one subgroup to the next"
                                        : found.level == OF_QUAD
                                            ? "this may differ from one quad to the next"
                                            : "this may differ from one thread to the next")));
}
static void need_bit(Walk *w, const uint64_t *asked, uint64_t bit, Spread spread, const Expr *e,
                     const Function *callee) {
    // What is the same for a group is so for its subgroups, and for their quads.
    for (Level level = OF_GROUP; level < DIFFERS; ++level) {
        if (asked[level] & bit) {
            need(w, spread, bit == FLOW ? FLOW : 0, e, callee, level);
            return;
        }
    }
}

// `spread`, of the argument `arg`, as a body has it that reads the fields of a `Thread`, a
// `Subgroup` and a `Pixel` itself, and knows nothing of those of another type.
static Spread passed(Spread spread, const Expr *arg) {
    Type type = arg->type;
    while (reference(type)) {
        type = *element_of(type);
    }
    return is_given(type) ? without_own(spread) : as_whole(spread);
}

// What `spread` of a function is where the call `e` gives its parameters `given`.
static Spread put_in(Spread spread, const Expr *e, const Spread *given) {
    const Span at = span_of(e->node);
    Spread found = spread_of(spread.level, at);
    if (spread.own) {
        found.own = true;
        found.own_at = at;
    }
    size_t nth = 0;
    for (const Expr *arg = e->first; arg; arg = arg->next, ++nth) {
        if (spread.params & param_bit(nth)) {
            found = join(found, passed(given[nth], arg));
        }
    }
    return found;
}

// Whether `e`, a call of what has no body here, gives a pointer to what another thread may write
// to. What a `Read` leads to stays as it is.
static bool leads_to_shared(const Expr *e) {
    return pointer(e->type) && !is_lang(e->first->type, LI_GPU_READ);
}

// Whether one of the arguments of the call `e` is the way of a ray, which goes on with each call,
// whoever makes it.
static bool asks_query(const Expr *e) {
    for (const Expr *arg = e->first; arg; arg = arg->next) {
        Type type = arg->type;
        while (reference(type)) {
            type = *element_of(type);
        }
        if (is_lang(type, LI_GPU_RAY_QUERY)) {
            return true;
        }
    }
    return false;
}

// Tells of the call `e` of `callee`, which needs the pixels beside its own, in what has none.
static void hold_to_pixels(const Walk *w, const Expr *e, const Function *callee) {
    const ShaderStage stage = w->function->started;
    if (!w->telling || stage == NOT_STARTED || stage == S_FRAGMENT) {
        return;
    }
    Syntax *s = w->function->module->syntax;
    diagnose(s, (Problem){
                    .span = span_of(e->node),
                    .text = COMBINE(s->arena, "`", (callee->origin ? callee->origin : callee)->name,
                                    "` goes by the pixels beside the one that it is for, and ",
                                    stage == S_COMPUTE ? "the threads of a dispatch"
                                    : stage == S_MESH  ? "the threads of a mesh"
                                    : stage == S_TASK  ? "the threads of a task"
                                                       : "the corners of a draw",
                                    " have none")});
}

static Spread walk_call(Walk *w, const Expr *e) {
    size_t count = 0;
    for (const Expr *arg = e->first; arg; arg = arg->next) {
        ++count;
    }
    Spread *given = NEW(w->arena, Spread, count);
    Spread all = same;
    size_t nth = 0;
    for (const Expr *arg = e->first; arg; arg = arg->next) {
        given[nth] = walk(w, arg);
        all = join(all, given[nth++]);
    }
    Function *callee = e->value.callee;
    if (stage_of(callee) != V_GPU) {
        return all;
    }
    const Function *called = runs(w->arena, w->function, callee);
    // One that only an instance knows is asked of there.
    if (!called) {
        return same;
    }
    const UniformMark mark = mark_of(called);
    const struct Uniformity *found = called->uniformity;
    uint64_t by_mark[DIFFERS] = {0};
    ask_by(by_mark, mark);
    const uint64_t *asked = found ? found->asked : by_mark;
    need_bit(w, asked, FLOW, under(w, 0), e, callee);
    if (asked[OF_QUAD] & FLOW) {
        hold_to_pixels(w, e, callee);
    }
    nth = 0;
    for (const Expr *arg = e->first; arg; arg = arg->next, ++nth) {
        need_bit(w, asked, param_bit(nth), found ? passed(given[nth], arg) : given[nth], arg,
                 callee);
    }
    Spread result = all;
    if (found) {
        result = put_in(found->result, e, given);
    } else if (leads_to_shared(e) || asks_query(e)) {
        result = join(result, spread_of(DIFFERS, span_of(e->node)));
    }
    nth = 0;
    for (const Expr *arg = e->first; arg; arg = arg->next, ++nth) {
        if (arg->type.kind == MUT_REF) {
            assign(w, arg, found ? put_in(found->written[nth], e, given) : all);
        }
    }
    if (mark.gives && (as_whole(result).level > mark.of_gives || result.params)) {
        return spread_of(mark.of_gives, span_of(e->node));
    }
    return result;
}

static void walk_loop(Walk *w, const Expr *e) {
    if (!*w->next_loop) {
        *w->next_loop = NEW(w->arena, LoopFlow, 1);
        **w->next_loop = (LoopFlow){.spread = same};
    }
    LoopFlow *flow = *w->next_loop;
    w->next_loop = &flow->next;
    Condition inner = {.spread = flow->spread, .depth = depth_of(w), .outer = w->condition};
    const Turns turns = {.condition = &inner, .outer = w->turns};
    w->condition = &inner;
    w->turns = &turns;
    const Expr *body = e->first;
    if (e->kind == WHILE) {
        const Spread cond = walk(w, body);
        inner.spread = join(inner.spread, cond);
        body = body->next;
    }
    (void)walk(w, body);
    w->condition = inner.outer;
    w->turns = turns.outer;
    if (!same_spread(flow->spread, inner.spread)) {
        flow->spread = inner.spread;
        w->has_changed = true;
    }
}

static Spread walk_match(Walk *w, const Expr *e) {
    const Expr *values = e->first;
    while (values && values->kind == ARM) {
        values = values->next;
    }
    Spread *spreads = NEW(w->arena, Spread, e->value.arity);
    Spread chosen = same;
    size_t nth = 0;
    for (const Expr *value = values; value; value = value->next) {
        spreads[nth] = walk(w, value);
        chosen = join(chosen, spreads[nth++]);
    }
    Spread result = same;
    size_t given = 0;
    for (const Expr *arm = e->first; arm != values; arm = arm->next) {
        const Expr *part = arm->first;
        nth = 0;
        for (const Expr *value = values; value; value = value->next) {
            bind(w, part, spreads[nth++], place_of(w, value));
            part = part->next;
        }
        if (arm->value.arm->guard) {
            chosen = join(chosen, within(w, chosen, arm->value.arm->guard));
        }
        result = join(result, within(w, chosen, part));
        given += part->type.kind != NEVER;
    }
    return given > 1 ? join(result, chosen) : result;
}

static Spread walk_block(Walk *w, const Expr *e) {
    const Expr *last = last_of(e);
    const Expr *tail = has_tail(e, last) ? last : NULL;
    Spread value = same;
    size_t count = 0;
    for (const Expr *stmt = e->first; stmt; stmt = stmt->next) {
        if (stmt->kind == DEFER) {
            ++count;
        } else if (stmt == tail) {
            value = walk(w, stmt);
        } else {
            (void)walk(w, stmt);
        }
    }
    // Each runs here, the last first, also for who returned before.
    const Expr **calls = (const Expr **)NEW(w->arena, const Expr *, count);
    size_t nth = 0;
    for (const Expr *stmt = e->first; stmt; stmt = stmt->next) {
        if (stmt->kind == DEFER) {
            calls[nth++] = stmt->first;
        }
    }
    while (nth) {
        (void)walk(w, calls[--nth]);
    }
    return value;
}

static Spread walk_parts(Walk *w, const Expr *e) {
    Spread found = same;
    for (const Expr *part = e->first; part; part = part->next) {
        found = join(found, walk(w, part));
    }
    return found;
}

// Goes through `e`, and gives for whom its value is the same.
static Spread walk(Walk *w, const Expr *e) {
    const Expr *part = e->first;
    switch (e->kind) {
    case BINDING: {
        const struct BoundSpread *bound = bound_of(w, e->value.binding);
        Spread spread = bound->spread;
        if (bound->names) {
            spread = join(spread, bound_of(w, bound->names)->spread);
        }
        if (spread.own) {
            spread.own_at = span_of(e->node);
        }
        return spread;
    }
    case LET: {
        const Spread spread = walk(w, part);
        bind(w, e, spread, place_of(w, part));
        return same;
    }
    case UNPACK: {
        const Expr *value = part->next;
        const Spread spread = walk(w, value);
        if (value->next) {
            (void)within(w, spread, value->next);
        }
        bind(w, part, spread, place_of(w, value));
        return same;
    }
    case CALL:
        return walk_call(w, e);
    case PROJECT:
        return field_of(w, walk(w, part), part->type, e->value.member->index, span_of(e->node));
    case IS: {
        const Spread spread = walk(w, part->next);
        bind(w, part, spread, place_of(w, part->next));
        return spread;
    }
    case BINARY:
        if (e->value.op == V_AND || e->value.op == V_OR) {
            const Spread lhs = walk(w, part);
            return join(lhs, within(w, lhs, part->next));
        }
        if (e->value.op >= V_ASSIGN) {
            const Spread value = walk(w, part->next);
            assign(w, part, join(value, walk(w, part)));
            return same;
        }
        return walk_parts(w, e);
    case BLOCK:
        return walk_block(w, e);
    case IF: {
        const Spread cond = walk(w, part);
        const Expr *then = part->next, *otherwise = then->next;
        const Spread value = within(w, cond, then);
        if (!otherwise) {
            return same;
        }
        const Spread either = join(value, within(w, cond, otherwise));
        const bool chosen = then->type.kind != NEVER && otherwise->type.kind != NEVER;
        return chosen ? join(cond, either) : either;
    }
    case CHOSEN:
        for (size_t i = 0; i < e->value.chosen && part; ++i) {
            part = part->next;
        }
        return part ? walk(w, part) : same;
    case WHILE:
    case LOOP:
        walk_loop(w, e);
        return same;
    case MATCH:
        return walk_match(w, e);
    case BREAK:
    case CONTINUE:
        assert(w->turns);
        leave(w, w->turns->condition);
        return same;
    case RETURN: {
        give(w, part ? walk(w, part) : same);
        Condition *function = w->condition;
        while (function->outer) {
            function = function->outer;
        }
        leave(w, function);
        for (const Turns *t = w->turns; t; t = t->outer) {
            leave(w, t->condition);
        }
        return same;
    }
    default:
        return walk_parts(w, e);
    }
}

static void walk_body(Walk *w) {
    Condition whole = {.spread = same};
    w->condition = &whole;
    w->next_loop = &w->loops;
    give(w, walk(w, w->function->body));
    w->condition = NULL;
}

static void go_through(Checked *checked, Function *f) {
    Arena *arena = checked->program->arena;
    Walk w = {.checked = checked, .arena = arena, .function = f, .result = same};
    ask_by(w.asked, mark_of(f));
    const size_t arity = written_arity(f);
    for (size_t i = 0; i < arity; ++i) {
        const Type type = f->params[i].type;
        struct BoundSpread *bound = bound_of(&w, &f->params[i]);
        if (f->started == NOT_STARTED) {
            bound->spread.params = param_bit(i);
        }
        // The threads of a draw are each for another corner, and those of a task each write what
        // its meshes are given.
        if (is_lang(type, LI_GPU_VERTEX) || (f->started == S_TASK && i == 1)) {
            bound->spread.level = DIFFERS;
            bound->spread.at = f->params[i].at->span;
        }
        if (is_given(type) || (f->started == S_FRAGMENT && i == 1)) {
            bound->spread.own = true;
            bound->spread.own_at = f->params[i].at->span;
        }
        // A change of what a reference is to is seen by who calls, whoever returned before it.
        bound->depth = reference(type) ? 0 : 1;
    }
    // Each turn has a name, a loop or the result differ more, which each does a few times at most.
    do {
        w.has_changed = false;
        walk_body(&w);
    } while (w.has_changed);
    w.telling = true;
    walk_body(&w);
    const Spread whole = as_whole(w.result);
    if (f->started == S_TASK && !f->is_alone && whole.level != OF_GROUP) {
        diagnose(f->module->syntax,
                 (Problem){.span = whole.at,
                           .text = "a task gives how many groups of meshes it starts, which is the "
                                   "same for all threads of its group, and this may differ"});
    }
    struct Uniformity *found = NEW(arena, struct Uniformity, 1);
    *found = (struct Uniformity){.result = w.result, .written = NEW(arena, Spread, arity)};
    for (Level level = OF_GROUP; level < DIFFERS; ++level) {
        found->asked[level] = w.asked[level];
    }
    for (size_t i = 0; i < arity; ++i) {
        found->written[i] =
            f->params[i].type.kind == MUT_REF ? bound_of(&w, &f->params[i])->spread : same;
    }
    f->uniformity = found;
}

// Goes through the bodies that calls of `f` lead to, and then through that of `f`, unless something
// that it leads to has an error, or leads back: what that gives is not known.
static void hold(Checked *checked, Function *f) {
    Arena *arena = checked->program->arena;
    f->next_gpu = NULL;
    Function *open = f;
    while (open) {
        Function *now = open;
        bool is_known = true, waits = false;
        for (const GpuCall *call = now->gpu_calls; call; call = call->next) {
            Function *called = runs(arena, now, call->called);
            if (!called || !child(called->node, R_BODY)) {
                continue;
            }
            if (!called->uniform_asked && called->body && !called->invalid) {
                called->uniform_asked = true;
                called->next_gpu = open;
                open = called;
                waits = true;
                break;
            }
            is_known = is_known && called->uniformity;
        }
        if (waits) {
            continue;
        }
        open = now->next_gpu;
        if (is_known) {
            go_through(checked, now);
        }
    }
}

void tell_differing(Checked *checked) {
    for (Function *f = checked->functions; f; f = f->next) {
        if (!f->origin && stage_of(f) == V_GPU && f->body && !f->invalid && !f->uniform_asked) {
            f->uniform_asked = true;
            hold(checked, f);
        }
    }
}
