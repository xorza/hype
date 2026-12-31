#include "kept_pointers.h"
#include "access.h"
#include "base/arena.h"
#include "loans.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/types/type.h"

// A local that holds a raw pointer to a value in no place, or a struct with one in it. A pointer
// holds no loan, so nothing but this check is told of it.
typedef struct Held Held;
struct Held {
    size_t holder;
    // The `&` or the `&mut` that the pointer was made of.
    const Instruction *lent;
    // Whether the holder has ended since it was given the pointer. The blocks that leave early come
    // before the one that goes on, and end the same locals in the same order.
    bool ended;
    // The last place where the value ended before its holder, which is in no place either.
    const Instruction *left;
    // Where the value had ended before a use of the pointer.
    const Instruction *kept;
    Held *next;
};
typedef struct {
    const Loans *loans;
    // The `&` of a value in no place that each local, a reference, was made by.
    const Instruction **lent;
    Held *first, **tail;
} Keeping;

static size_t derefs(const Projection *path) {
    size_t count = 0;
    for (; path; path = path->parent) {
        count += path->kind == DEREF_PATH;
    }
    return count;
}
static bool starts_behind(const Projection *path) {
    while (path && path->parent) {
        path = path->parent;
    }
    return path && path->kind == DEREF_PATH;
}
static bool unnamed(const Keeping *k, size_t slot) {
    return slot > k->loans->function->arity && !k->loans->locals[slot].local->name;
}
static void hold(Keeping *k, size_t holder, const Instruction *lent) {
    for (const Held *held = k->first; held; held = held->next) {
        if (held->holder == holder && held->lent == lent && !held->ended) {
            return;
        }
    }
    Held *held = NEW(k->loans->scratch, Held, 1);
    *held = (Held){.holder = holder, .lent = lent};
    *k->tail = held;
    k->tail = &held->next;
}
// `to` holds what `from` does.
static void pass_on(Keeping *k, size_t from, size_t to) {
    Held *const *end = k->tail;
    for (Held **held = &k->first; held != end; held = &(*held)->next) {
        if ((*held)->holder == from) {
            hold(k, to, (*held)->lent);
        }
    }
}
static void lend_again(Keeping *k, size_t from, size_t to) {
    if (k->lent[from]) {
        k->lent[to] = k->lent[from];
    }
}
static void assign(Keeping *k, const Instruction *i) {
    // What a reference leads to is not known to end, as the result does not.
    const size_t holder = derefs(i->field) ? 0 : i->dest;
    const Operand *from = i->args;
    if (i->kind == ASSEMBLE || i->kind == REPEAT_VALUE) {
        for (size_t j = 0; j < i->arg_count; j++) {
            if (from[j].slot != SIZE_MAX) {
                pass_on(k, from[j].slot, holder);
            }
        }
        return;
    }
    if ((i->kind != ADDRESS && i->kind != COPY && i->kind != TO_SLICE &&
         (i->kind != CAST || i->data.cast != CAST_TO_POINTER)) ||
        from->slot == SIZE_MAX) {
        return;
    }
    if (i->kind == ADDRESS) {
        const size_t steps = derefs(from->field);
        if (!steps && unnamed(k, from->slot)) {
            k->lent[i->dest] = i;
        } else if (steps == 1 && starts_behind(from->field)) {
            lend_again(k, from->slot, i->dest);
        }
        return;
    }
    if (!from->field && i->kind == CAST) {
        if (k->lent[from->slot]) {
            hold(k, holder, k->lent[from->slot]);
        }
    } else if (!from->field && !i->field) {
        lend_again(k, from->slot, i->dest);
    }
    if (!from->field || pointer(from->type)) {
        pass_on(k, from->slot, holder);
    }
}
static void use(const Keeping *k, size_t slot) {
    for (Held *held = k->first; held; held = held->next) {
        if (held->holder == slot && held->left) {
            held->kept = held->left;
        }
    }
}
static void end(const Keeping *k, const Instruction *dead) {
    for (Held *held = k->first; held; held = held->next) {
        if (held->holder == dead->dest) {
            held->ended = true;
        }
        if (held->lent->args[0].slot != dead->dest) {
            continue;
        }
        if (unnamed(k, held->holder)) {
            // One path that leaves early may end what the way on still reads.
            held->left = held->ended ? NULL : dead;
            held->kept = NULL;
        } else if (!held->ended && !held->kept) {
            held->kept = dead;
        }
    }
}
static bool makes_pointers(const Mir *mir) {
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind == CAST && i->data.cast == CAST_TO_POINTER) {
                return true;
            }
        }
    }
    return false;
}

// What a call is given is its own to let go of, and what it gives back is not known.
void check_kept_pointers(const Loans *loans) {
    const Mir *mir = loans->function->mir;
    if (!makes_pointers(mir)) {
        return;
    }
    Keeping k = {.loans = loans,
                 .lent =
                     (const Instruction **)NEW(loans->scratch, const Instruction *, mir->count)};
    for (size_t j = 0; j < mir->count; j++) {
        k.lent[j] = NULL;
    }
    k.tail = &k.first;
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind == DEAD) {
                end(&k, i);
            } else if (i->kind >= COPY && i->kind <= INVOKE) {
                assign(&k, i);
                for (size_t j = 0; j < i->arg_count; j++) {
                    if (i->args[j].slot != SIZE_MAX) {
                        use(&k, i->args[j].slot);
                    }
                }
            }
        }
    }
    for (const Held *held = k.first; held; held = held->next) {
        bool told = !held->kept;
        for (const Held *before = k.first; before != held && !told; before = before->next) {
            told = before->kept && before->lent == held->lent;
        }
        if (!told) {
            ended_value(loans, held->lent, OUTLIVES_POINTER, held->kept->at->node);
        }
    }
}
