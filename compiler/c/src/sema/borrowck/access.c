#include "access.h"
#include "base/arena.h"
#include "loans.h"
#include "search.h"
#include "sema/hir/hir.h"
#include "sema/mir/constants.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef enum { READ, LEND, RESERVE, LEND_MUT, MOVE_VALUE, ASSIGN, DESTROY_VALUE, END } Access;

// The step before one that leads into a value: a range that another position follows is passed
// over, as `xs[0..2][0]` is the value `xs[0]`, and two paths are told apart step by step.
static const Projection *step_out(const Projection *path) {
    const bool position = path->kind >= INDEX_PATH;
    path = path->parent;
    while (position && path && path->kind == RANGE_PATH) {
        path = path->parent;
    }
    return path;
}
static size_t length(const Projection *p) {
    size_t count = 0;
    for (; p; p = step_out(p)) {
        count++;
    }
    return count;
}
static bool overlaps(const Projection *lent, const Projection *used, Access how) {
    const size_t a = length(lent), b = length(used);
    for (size_t n = a; n > b; --n) {
        if (!lent) {
            abort();
        }
        if ((how == END || how == ASSIGN) && lent->kind == DEREF_PATH) {
            return false;
        }
        lent = step_out(lent);
    }
    for (size_t n = b; n > a; --n) {
        if (!used) {
            abort();
        }
        used = step_out(used);
    }
    // Paths run back to the root. The difference nearest the root decides:
    // two indices may alias, as may the fields of distinct variants.
    bool overlap = true;
    while (lent) {
        assert(used);
        if (lent->kind != used->kind) {
            overlap = lent->kind >= INDEX_PATH && used->kind >= INDEX_PATH;
        } else if (lent->kind == FIELD_PATH &&
                   lent->step.member->index != used->step.member->index) {
            overlap = lent->step.member->variant != used->step.member->variant;
        } else if (lent->kind >= INDEX_PATH &&
                   (lent->step.range.start != used->step.range.start ||
                    (lent->kind == RANGE_PATH && lent->step.range.end != used->step.range.end))) {
            overlap = true;
        }
        lent = step_out(lent);
        used = step_out(used);
    }
    return overlap;
}
// Whether a path goes through a pointer after its first steps.
static bool past_pointer(const Projection *path, size_t first) {
    for (size_t n = length(path); n > first; --n, path = step_out(path)) {
        if (!path) {
            abort();
        }
        if (path->kind == DEREF_PATH && pointer(path->container)) {
            return true;
        }
    }
    return false;
}
// What an `ADDRESS` lends, or the value that an `ERASE_TYPE` is given.
static const Expr *lent_by(const Instruction *loan) {
    return loan->kind == ADDRESS ? loan->data.address.of : loan->data.erased.owned;
}
// What is lent as the source writes it, where that is one line: the place shown under the error
// has the rest.
static const char *lent_name(const Loans *loans, const Instruction *loan) {
    const Local *local = loans->locals[loan->args[0].slot].local;
    const Expr *of = lent_by(loan);
    const char *name = of->kind == BOUND && local->name
                           ? local->name
                           : node_text(loans->arena, loans->syntax, of->node);
    return strchr(name, '\n') ? "this value" : combine(loans->arena, "`", name, "`");
}
static void message(const Loans *loans, const Instruction *loan, const Node *at, Access how) {
    static const char *const reason[] = {[READ] = "reads it",
                                         [LEND] = "lends it",
                                         [RESERVE] = "lends it as `&mut`",
                                         [LEND_MUT] = "lends it as `&mut`",
                                         [MOVE_VALUE] = "moves it",
                                         [ASSIGN] = "assigns to it",
                                         [DESTROY_VALUE] =
                                             "runs a destructor, which may change it"};
    if (how != DESTROY_VALUE) {
        const Span blame = span_of(at), original = span_of(loan->at->node);
        for (size_t j = 0; j < loans->syntax->problems.count; j++) {
            const Problem *problem = &loans->syntax->problems.items[j];
            if (problem->span.start == blame.start && problem->span.end == blame.end &&
                problem->note && problem->note_span.start == original.start &&
                problem->note_span.end == original.end) {
                return;
            }
        }
    }
    Arena *arena = loans->arena;
    const char *lent = loan->type.kind == MUT_REF ? " is lent as `&mut`" : " is lent";
    const char *start = combine(arena, lent_name(loans, loan), lent, "");
    diagnose(
        loans->syntax,
        (Problem){.span = how == DESTROY_VALUE ? at->last->span : span_of(at),
                  .text = combine(arena, start, ", and the loan is still used: this ", reason[how]),
                  .note_file = &loans->syntax->file,
                  .note_span = span_of(loan->at->node),
                  .note = "lent here"});
}
void ended_value(const Loans *loans, const Instruction *loan, Escape escape, const Node *at) {
    const Local *local = loans->locals[loan->args[0].slot].local;
    const bool result = escape == OUTLIVES_RESULT;
    const Expr *of = lent_by(loan);
    const char *name = loan->kind == ERASE_TYPE ? "this value" : lent_name(loans, loan);
    const char *text =
        escape == OUTLIVES_CONSTANT
            ? combine(loans->arena, name,
                      " ends, and a reference to it is given for a type that an `impl` gives as "
                      "one to constant data",
                      "")
        : result
            ? combine(loans->arena, "the result refers to ", name, ", which ends with the call")
        : escape == OUTLIVES_POINTER
            ? combine(loans->arena, name, " ends while a raw pointer to it is kept", "")
            : combine(loans->arena, name, " ends while a reference to it is still used", "");
    const Expr *base = of;
    while (base->kind == PROJECT || base->kind == INDEX || base->kind == SLICE) {
        base = base->first;
    }
    Note *why = NULL;
    if (!local->name && base->kind == CLOSURE) {
        why = NEW(loans->arena, Note, 1);
        *why =
            (Note){.text = "a closure lives as long as the program where it captures nothing and "
                           "its function has no type parameter: another is bound first, as `let f "
                           "= |x: i32| x + n`, and is lent as `&f` or given as `f.move()`"};
    } else if (!local->name && loan->type.kind == SHARED_REF && !copyable(local->type) &&
               (base->kind == GLOBAL || promotable(of))) {
        why = NEW(loans->arena, Note, 1);
        *why = (Note){.text = combine(
                          loans->arena,
                          "a constant lives as long as the program where its type is `Copy`, and `",
                          local->type.name, "` is not")};
    }
    diagnose(
        loans->syntax,
        (Problem){.more_notes = why,
                  .note_count = why ? 1U : 0U,
                  .span = span_of(loan->at->node),
                  .text = text,
                  .note_file = &loans->syntax->file,
                  .note_span = local->name ? at->last->span : span_of(at),
                  .note = local->name ? "it ends here"
                          : of->node->kind == N_STR
                              ? "a text with `${…}` ends with its statement: `String.from` keeps it"
                              : "a value in no place ends with its statement"});
}
struct Conflict {
    Loan *loan;
    Access how;
    const Node *at;
    Conflict *next;
};

static bool overwritten(const Projection *lent, const Projection *written) {
    size_t a = length(lent), b = length(written);
    if (a < b) {
        return false;
    }
    while (a > b) {
        lent = step_out(lent);
        --a;
    }
    for (; written; written = step_out(written), lent = step_out(lent)) {
        if (written->kind >= INDEX_PATH || written->kind != lent->kind ||
            (written->kind == FIELD_PATH && written->step.member != lent->step.member)) {
            return false;
        }
    }
    return true;
}

static bool through_destructor(const Projection *lent, const Projection *used) {
    const size_t stop = length(used);
    bool through = false, owned = false;
    for (size_t n = length(lent); n > stop; --n, lent = step_out(lent)) {
        if (lent->kind == DEREF_PATH) {
            if (lent->container.kind == SHARED_REF) {
                return false;
            }
            through = true;
            owned = false;
        } else if (through && has_destructor(lent->container)) {
            owned = true;
        }
    }
    return owned;
}

typedef struct {
    const Loans *loans;
    Loan *loan;
    Point *point;
    const Instruction *made;
    bool activated;
} Visit;

static void access_place(Visit visit, size_t slot, const Projection *field, const Node *at,
                         Access how) {
    const Instruction *loan = visit.made;
    const Projection *lent = visit.loan->field;
    const bool is_matched = loan->kind == ADDRESS && loan->data.address.is_matched;
    // Of what is matched, what leads to it stays too. What a pointer leads to is none of it.
    if (slot != loan->args[0].slot || !at ||
        !overlaps(lent, field, is_matched && how != DESTROY_VALUE ? MOVE_VALUE : how) ||
        (is_matched && past_pointer(field, length(lent)))) {
        return;
    }
    if ((how == READ || how == LEND || how == RESERVE) && loan->kind == ADDRESS &&
        (loan->type.kind == SHARED_REF || (loan->data.address.is_reserved && !visit.activated))) {
        return;
    }
    if (how == DESTROY_VALUE && !through_destructor(lent, field)) {
        return;
    }
    Conflict **tail = &visit.point->conflicts;
    while (*tail) {
        if ((*tail)->at == at && (*tail)->how == how &&
            (*tail)->loan->made->instruction->args[0].slot == slot) {
            return;
        }
        tail = &(*tail)->next;
    }
    *tail = NEW(visit.loans->scratch, Conflict, 1);
    **tail = (Conflict){.loan = visit.loan, .at = at, .how = how};
}

static const Node *use_site(const Expr *e) {
    return e->kind == TAKE ? e->first->node : e->node;
}
static bool check_point(Visit *v) {
    const Instruction *i = v->point->instruction;
    const Function *f = v->loans->function;
    const size_t lent = v->made->args[0].slot;
    if (i->kind == DEINIT && i->at) {
        access_place(*v, i->dest, i->field, use_site(i->at), MOVE_VALUE);
    } else if (i->kind == DEAD) {
        access_place(*v, i->dest, NULL, i->at->node, END);
    } else if (i->kind == RET) {
        if (lent && lent <= f->arity) {
            access_place(*v, lent, NULL, (i->at ? i->at : f->body)->node, END);
        }
    } else if (v->point->destroying) {
        if (i->dest == lent) {
            const Expr *end = i->data.end ? i->data.end : i->at;
            access_place(*v, lent, i->field, end ? end->node : f->body->node, DESTROY_VALUE);
        }
    } else {
        for (size_t j = 0; j < i->arg_count; ++j) {
            const Operand arg = i->args[j];
            if (arg.slot != lent) {
                continue;
            }
            if (i->kind == ADDRESS) {
                const Access how = i->data.address.is_reserved ? RESERVE
                                   : i->type.kind == MUT_REF   ? LEND_MUT
                                                               : LEND;
                access_place(*v, lent, arg.field, lent_by(i)->node, how);
            } else if (i->kind == ERASE_TYPE && i->data.erased.owned) {
                access_place(*v, lent, arg.field, lent_by(i)->node, MOVE_VALUE);
            } else if (arg.source.use) {
                const Access how = arg.moving ? MOVE_VALUE : READ;
                access_place(*v, lent, arg.field, use_site(arg.source.use), how);
            }
        }
        if (i->kind == INVOKE) {
            for (size_t j = 0; j < i->arg_count; ++j) {
                const size_t slot = i->args[j].slot;
                if (slot == SIZE_MAX) {
                    continue;
                }
                const Instruction *reserved = v->loans->locals[slot].reserved;
                if (reserved == v->made) {
                    v->activated = true;
                } else if (reserved) {
                    access_place(*v, reserved->args[0].slot, reserved->args[0].field,
                                 lent_by(reserved)->node, LEND_MUT);
                }
            }
        }
        if (i->at && i->kind >= COPY && i->kind <= INVOKE && i->dest == lent) {
            access_place(*v, lent, i->field, i->at->node, ASSIGN);
        }
    }
    return (i->kind < DEAD || i->kind > INVOKE || i->dest != lent ||
            !overwritten(v->loan->field, i->field)) &&
           i != v->made;
}

static void lifetime(const Loans *loans, Search *found, Loan *loan) {
    reach(found, &loan->lifetime, NULL);
    const Lifetime *kept = next_met(found, &loan->lifetime);
    for (const Lifetime *p = kept; p; p = next_met(found, p)) {
        if (p->slot <= loans->function->arity || p == &loans->constant) {
            loan->universal = true;
            if (!p->slot) {
                loan->escape = OUTLIVES_RESULT;
                return;
            }
            if (p == &loans->constant) {
                loan->escape = OUTLIVES_CONSTANT;
            }
        }
    }
    if (!loan->universal) {
        for (const Lifetime *p = kept; p; p = next_met(found, p)) {
            if (p->slot == SIZE_MAX) {
                continue;
            }
            for (const LiveRange *range = loans->locals[p->slot].live; range; range = range->next) {
                for (Point *q = range->begin; q != range->end; ++q) {
                    q->live = loan;
                }
            }
        }
    }
}

static bool arrive(Visit v, Point *point) {
    if ((!v.loan->universal && point->live != v.loan) ||
        (point->reached == v.loan && (point->activated || !v.activated))) {
        return false;
    }
    point->reached = v.loan;
    point->activated = v.activated;
    return true;
}

static void queue_block(Visit v, const BasicBlock *block, Point **queue, size_t *end) {
    Point *point = v.loans->regions[block->id].points;
    if (arrive(v, point)) {
        assert(*end < 1 + 2 * v.loans->function->mir->block_count);
        queue[(*end)++] = point;
    }
}

void check_access(const Loans *loans, Search *found) {
    if (!loans->first) {
        return;
    }
    // Only the initial visit starts inside a block. Each entry can be reached
    // first with a reservation and once more with the loan activated.
    Point **queue =
        (Point **)NEW(loans->scratch, Point *, 1 + 2 * loans->function->mir->block_count);
    for (Loan *loan = loans->first; loan; loan = loan->next) {
        lifetime(loans, found, loan);
        Visit v = {.loans = loans, .loan = loan, .made = loan->made->instruction};
        assert(v.made->next);
        if (!arrive(v, loan->made + 1)) {
            continue;
        }
        queue[0] = loan->made + 1;
        size_t end = 1;
        for (size_t next = 0; next < end; ++next) {
            v.point = queue[next];
            v.activated = v.point->activated;
            while (check_point(&v)) {
                const Instruction *i = v.point->instruction;
                if (!i->next) {
                    for (size_t j = 0; j < successor_count(i); ++j) {
                        queue_block(v, successor(i, j), queue, &end);
                    }
                    break;
                }
                if (!arrive(v, v.point + 1)) {
                    break;
                }
                ++v.point;
            }
        }
    }
    for (size_t j = 0; j < loans->function->mir->block_count; ++j) {
        const Region *block = &loans->regions[j];
        for (size_t k = 0; k < block->count; ++k) {
            for (const Conflict *c = block->points[k].conflicts; c; c = c->next) {
                Loan *loan = c->loan;
                if (c->how != END) {
                    message(loans, loan->made->instruction, c->at, c->how);
                } else if (!loan->reported_end) {
                    loan->reported_end = true;
                    ended_value(loans, loan->made->instruction, loan->escape, c->at);
                }
            }
        }
    }
}
