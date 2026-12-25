#include "loans.h"
#include "lower.h"
#include <stdlib.h>
#include <string.h>

typedef enum { READ, LEND, RESERVE, LEND_MUT, MOVE_VALUE, ASSIGN, END } Access;

static size_t length(const Projection *p) {
    size_t count = 0;
    for (; p; p = p->parent) {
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
        lent = lent->parent;
    }
    for (size_t n = b; n > a; --n) {
        if (!used) {
            abort();
        }
        used = used->parent;
    }
    while (lent) {
        if (!used) {
            abort();
        }
        if ((lent->kind != used->kind && (lent->kind < INDEX_PATH || used->kind < INDEX_PATH)) ||
            (lent->kind == FIELD_PATH && lent->member->index != used->member->index)) {
            return false;
        }
        lent = lent->parent;
        used = used->parent;
    }
    return true;
}
static const char *extract(const Loans *loans, const Node *node) {
    const Span span = span_of(node);
    const char *data = loans->syntax->file.text.data;
    return copy_text(loans->arena, (Text){data + span.start, span.end - span.start});
}
static void message(const Loans *loans, const Instruction *loan, const Node *at, Access how) {
    static const char *const reason[] = {[READ] = "reads it",
                                         [LEND] = "lends it",
                                         [RESERVE] = "lends it as `&mut`",
                                         [LEND_MUT] = "lends it as `&mut`",
                                         [MOVE_VALUE] = "moves it",
                                         [ASSIGN] = "assigns to it"};
    if (how == LEND_MUT || how == MOVE_VALUE) {
        const Span blame = span_of(at), original = span_of(loan->at->node);
        for (size_t j = 0; j < loans->syntax->problem_count; j++) {
            const Problem *problem = &loans->syntax->problems[j];
            if (problem->span.start == blame.start && problem->span.end == blame.end &&
                problem->note && problem->note_span.start == original.start &&
                problem->note_span.end == original.end) {
                return;
            }
        }
    }
    Arena *arena = loans->arena;
    const char *name = loan->at->first->kind == BOUND && loans->locals[loan->left.slot]->name
                           ? loans->locals[loan->left.slot]->name
                           : extract(loans, loan->at->first->node);
    const char *lent = loan->at->type.kind == MUT_REF ? "` is lent as `&mut`" : "` is lent";
    const char *start = combine(arena, "`", name, lent);
    diagnose(
        loans->syntax,
        (Problem){.span = span_of(at),
                  .text = combine(arena, start, ", and the loan is still used: this ", reason[how]),
                  .note_file = &loans->syntax->file,
                  .note_span = span_of(loan->at->node),
                  .note = "lent here"});
}
static void ended(const Loans *loans, const Instruction *loan, size_t holder, const Node *at) {
    const Local *local = loans->locals[loan->left.slot];
    const bool result = !holder;
    const Expr *of = loan->at->first;
    const char *name = local->name && of->kind == BOUND ? local->name : extract(loans, of->node);
    const char *text =
        !result && loan->at->kind == OWN ? "this value ends while a reference to it is still used"
        : result
            ? combine(loans->arena, "the result refers to `", name, "`, which ends with the call")
            : combine(loans->arena, "`", name, "` ends while a reference to it is still used");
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
    } else if (!local->name && loan->at->type.kind == SHARED_REF && !copyable(local->type) &&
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
static void access_place(Loans *loans, size_t slot, const Projection *field, const Node *at,
                         Access how, const Instruction *activating) {
    for (size_t j = 0; j < loans->count; ++j) {
        const size_t holder = loans->active[j];
        for (const Origin *p = loans->values[holder].origins; p; p = p->next) {
            const Instruction *loan = p->loan;
            if (!loan || loan == activating || loan->left.slot != slot ||
                !overlaps(loan->left.field, field, how)) {
                continue;
            }
            if (how == END) {
                ended(loans, loan, holder, at);
                return;
            }
            if (how == READ || how == LEND || how == RESERVE) {
                if (loan->at->type.kind == SHARED_REF ||
                    (loan->at->value.reserved && holder == loan->dest)) {
                    continue;
                }
            }
            message(loans, loan, at, how);
            return;
        }
    }
}
static void check_input(Loans *loans, const Instruction *i, Operand arg) {
    if (arg.slot == SIZE_MAX) {
        return;
    }
    if (i->kind == ADDRESS) {
        const Access how = i->at->value.reserved         ? RESERVE
                           : i->at->type.kind == MUT_REF ? LEND_MUT
                                                         : LEND;
        access_place(loans, arg.slot, arg.field, i->at->first->node, how, NULL);
    } else if (arg.use) {
        const Expr *source = arg.use->kind == TAKE ? arg.use->first : arg.use;
        access_place(loans, arg.slot, arg.field, source->node, arg.moving ? MOVE_VALUE : READ,
                     NULL);
    }
    if (i->kind == INVOKE && arg.type.kind == MUT_REF) {
        for (const Origin *p = loans->values[arg.slot].origins; p; p = p->next) {
            const Instruction *loan = p->loan;
            if (loan && loan->dest == arg.slot && loan->at->value.reserved) {
                access_place(loans, loan->left.slot, loan->left.field, loan->at->node, LEND_MUT,
                             loan);
            }
        }
    }
}
void check_access(Loans *loans, const Instruction *i) {
    if (!loans->count) {
        return;
    }
    if (i->kind == DEINIT && i->at) {
        const Expr *source = i->at->kind == TAKE ? i->at->first : i->at;
        access_place(loans, i->dest, i->field, source->node, MOVE_VALUE, NULL);
    } else if (i->kind == DEAD) {
        access_place(loans, i->dest, NULL, i->at->node, END, NULL);
    } else if (i->kind == RET) {
        for (size_t j = 1; j <= loans->function->arity; j++) {
            access_place(loans, j, NULL, loans->function->body->node, END, NULL);
        }
    } else {
        for (size_t j = 0; j < input_count(i); j++) {
            check_input(loans, i, input_at(i, j));
        }
        if (i->at && i->kind >= COPY && i->kind <= INVOKE && i->dest != SIZE_MAX && i->dest &&
            loans->locals[i->dest]->name) {
            access_place(loans, i->dest, i->field, i->at->node, ASSIGN, NULL);
        }
    }
}
static void returned(Loans *loans, const Instruction *i, const Binding *from) {
    const Function *f = loans->function;
    const Node *source = child(f->node, R_FROM);
    const char *why = NULL;
    if (source && source->kind == N_STATIC) {
        why = "`, and `from static` says that it refers to nothing lent";
    } else if (source) {
        why = "`, and a result with a `from` depends on what that names alone";
    } else if (f->owner.name && f->arity && !strcmp(f->params[0].name, "self")) {
        why = reference(f->params[0].type)
                  ? "`, and a method's result depends on `self` alone, unless `from` after its "
                    "type names others"
                  : "`, and the result of a method that takes `self` by value depends on what that "
                    "refers to alone, unless `from` after its type names others";
    } else {
        why = "`, and a function's result depends on its one parameter that holds a reference, "
              "unless `from` after its type names others";
    }
    diagnose(loans->syntax,
             (Problem){.span = span_of(i->at->node),
                       .text = combine(loans->arena, "the result refers to `", from->name, why)});
}
void check_store(Loans *loans, const Instruction *i, const Origin *origins) {
    if (!i->at) {
        return;
    }
    if (!i->dest) {
        for (const Origin *p = origins; p; p = p->next) {
            const Binding *b = p->parameter;
            if (b && (b->source == NO_BORROW || (b->source == BORROW_INNER && !p->inner))) {
                returned(loans, i, b);
                return;
            }
        }
        return;
    }
    const Projection *field = i->field;
    while (field && field->kind != DEREF_PATH) {
        field = field->parent;
    }
    if (!field) {
        return;
    }
    for (const Origin *dest = loans->values[i->dest].origins; dest; dest = dest->next) {
        if (!dest->parameter) {
            continue;
        }
        for (const Origin *p = origins; p; p = p->next) {
            if (p->parameter && p->parameter != dest->parameter) {
                const char *start = combine(loans->arena, "a reference from `", p->parameter->name,
                                            "` is stored in what `");
                diagnose(loans->syntax,
                         (Problem){.span = span_of(i->at->node),
                                   .text = combine(loans->arena, start, dest->parameter->name,
                                                   "` reaches, which no signature can show: the "
                                                   "function returns a new value instead")});
                return;
            }
        }
    }
}
