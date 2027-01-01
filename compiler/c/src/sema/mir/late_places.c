#include "late_places.h"
#include "base/arena.h"
#include "bounds.h"
#include "builder.h"
#include "calls.h"
#include "mir.h"
#include "operands.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/type.h"
#include "syntax/node.h"
#include "values.h"
#include <assert.h>

struct Position {
    Operand value;
    const Position *next;
};

static bool lending(const Expr *e) {
    return e->kind == CALL && e->lends_place;
}
const Expr *lent_from(const Expr *call) {
    if (!lending(call)) {
        return NULL;
    }
    assert(call->first->kind == BORROW);
    return call->first->first;
}
bool late_place(const Expr *e) {
    while (e->kind == PROJECT || e->kind == DEREF || e->kind == INDEX || e->kind == SLICE) {
        if (e->kind == DEREF && lending(e->first)) {
            return true;
        }
        e = e->first;
    }
    return false;
}
typedef struct {
    LatePlace *late;
    const Position **tail;
} Parts;
static void position(Lowering *l, Parts *parts, const Expr *e) {
    parts->late->base_old = parts->late->base_old || !inert(e);
    Position *added = NEW(l->b.storage, Position, 1);
    *added = (Position){.value = in_temp(l, e)};
    *parts->tail = added;
    parts->tail = &added->next;
}
static void evaluate(Lowering *l, Parts *parts, const Expr *e) {
    const Expr *of = e->first;
    if (e->kind == DEREF && lending(of)) {
        const Expr *from = lent_from(of), *index = of->first->next;
        if (late_place(from)) {
            evaluate(l, parts, from);
        } else {
            parts->late->from = from;
            parts->late->base = place_operand(l, from);
        }
        if (index) {
            position(l, parts, index);
            parts->late->repeatable = parts->late->repeatable && copyable(index->type);
        }
        return;
    }
    evaluate(l, parts, of);
    if (e->kind == INDEX || e->kind == SLICE) {
        for (const Expr *at = of->next; at; at = at->next) {
            position(l, parts, at);
        }
    }
}
LatePlace put_off(Lowering *l, const Expr *e) {
    LatePlace late = {.place = e, .repeatable = true};
    Parts parts = {.late = &late, .tail = &late.positions};
    evaluate(l, &parts, e);
    return late;
}

typedef struct {
    const LatePlace *late;
    const Position *next;
    TypeKind kind;
} Reach;
static Operand next_position(Reach *r) {
    assert(r->next);
    const Operand value = r->next->value;
    r->next = r->next->next;
    return value;
}
// What lends as `&` what `callee` lends as `&mut`.
static Function *shared_lender(Lowering *l, const Function *callee) {
    const Lang lang = callee->trait ? LI_INDEX : LI_BOX_GET;
    const Item *item = l->b.checked->lang.items[lang];
    Function *decl = callee->trait ? method_of(item->value.trait, "index") : item->value.function;
    Arena *arena = l->b.checked->program->arena;
    Function *shared = function_instance(arena, decl, callee->generics);
    if (shared->trait) {
        (void)resolve_method(arena, shared);
    }
    return shared;
}
static Operand lend(Lowering *l, Reach *r, const Expr *call, Operand from) {
    const Expr *lent = call->first;
    Function *callee = call->value.callee;
    Type as = lent->type, result = call->type;
    if (r->kind == SHARED_REF) {
        callee = shared_lender(l, callee);
        as = reference_to(l->b.checked->program->arena, SHARED_REF, lent->first->type);
        result = callee->result;
    }
    const size_t arity = written_arity(callee);
    Operand *args = NEW(l->b.storage, Operand, arity);
    args[0] = lend_place(l, lent, as, from);
    if (arity > 1) {
        args[1] = next_position(r);
    }
    const size_t dest = local(l, result, NULL);
    call_item(l, call, callee, args, arity, dest);
    return (Operand){.type = result, .slot = dest};
}
static Operand reach_part(Lowering *l, Reach *r, const Expr *e) {
    const Expr *of = e->first;
    Operand reached = {0};
    if (e->kind == DEREF && lending(of)) {
        const Expr *from = lent_from(of);
        const Operand base = from == r->late->from ? r->late->base : reach_part(l, r, from);
        reached = pointed_to(l->b.storage, lend(l, r, of, base));
        reached.source.use = e;
    } else {
        const Operand base = reach_part(l, r, of);
        if (e->kind == DEREF) {
            reached = pointed_to(l->b.storage, base);
        } else if (e->kind == PROJECT) {
            reached = project(l->b.storage, base, e->value.member);
        } else {
            Operand start = {.slot = SIZE_MAX}, end = {.slot = SIZE_MAX};
            const Expr *at = of->next;
            if (e->kind == INDEX || child(required(e->node, R_INDEX), R_START)) {
                start = next_position(r);
                at = at->next;
            }
            if (at) {
                end = next_position(r);
            }
            reached = part_of(l, e, base, start, end);
        }
        if (reached.source.use) {
            reached.source.use = e;
        }
    }
    if (e->type.kind == NEVER) {
        stop_after_never(l);
    }
    return reached;
}
Operand reach_place(Lowering *l, const LatePlace *late, TypeKind kind, bool old) {
    if (old || late->base_old) {
        recheck(l, late->base, late->from);
    }
    Reach r = {.late = late, .next = late->positions, .kind = kind};
    return reach_part(l, &r, late->place);
}

typedef struct {
    const Binding *root;
    size_t *fields, count;
} Path;
// The binding that `e` is or is a part of, if it is one's, and the fields that lead there from it,
// the last first, up to a value of an array.
static Path path_to(Arena *arena, const Expr *e) {
    size_t length = 0;
    for (const Expr *step = e; step; step = step->first) {
        length += step->kind == PROJECT;
    }
    Path path = {.fields = NEW(arena, size_t, length)};
    for (; e; e = e->first) {
        if (e->kind == BINDING) {
            path.root = e->value.binding;
            return path;
        }
        if (e->kind == PROJECT) {
            path.fields[path.count++] = e->value.member->index;
        } else if (e->kind == INDEX || e->kind == SLICE) {
            path.count = 0;
        } else if (e->kind != DEREF && e->kind != TAKE) {
            return path;
        }
    }
    return path;
}
static bool overlap(Path a, Path b) {
    for (size_t i = 1; i <= a.count && i <= b.count; ++i) {
        if (a.fields[a.count - i] != b.fields[b.count - i]) {
            return false;
        }
    }
    return a.root == b.root;
}
static bool is_path(const Expr *e) {
    while (e->kind == PROJECT || e->kind == DEREF || e->kind == TAKE) {
        e = e->first;
    }
    return e->kind == BINDING;
}
static bool uses(Arena *arena, Path from, const Expr *value) {
    if (is_path(value)) {
        return overlap(from, path_to(arena, value));
    }
    for (const Expr *part = value->first; part; part = part->next) {
        if (uses(arena, from, part)) {
            return true;
        }
    }
    return false;
}
bool used_in(Lowering *l, const Expr *from, const Expr *value) {
    const Path path = path_to(l->b.storage, from);
    return path.root && uses(l->b.storage, path, value);
}
