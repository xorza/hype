#include "loan_signature.h"
#include "base/arena.h"
#include "loan_call.h"
#include "loans.h"
#include "same_regions.h"
#include "sema/check/effects.h"
#include "sema/check/methods.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/regions.h"
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

typedef struct {
    Loans *loans;
    Contract contract;
} Signature;

typedef enum { WRITTEN, BY_PARAMETER, BY_ASSOCIATION, BY_CAPTURE } ResultOrigin;

static ResultOrigin result_origin(Signature s, size_t position) {
    const Function *f = s.loans->function;
    if (s.contract.declaration) {
        const SourceRegion source =
            declared_region(s.contract.declaration->result, f->result, position);
        if (source.parameter) {
            return source.parameter->projection ? BY_ASSOCIATION : BY_PARAMETER;
        }
    }
    if (f->enclosing && f->callable.kind == FUNCTION_TYPE &&
        given_region(signature_of(f->callable), position)) {
        return BY_CAPTURE;
    }
    return WRITTEN;
}

// What the region at `position` of the parameter in `slot` is to the one at `at` of the result.
static Tie permitted(Signature s, size_t slot, size_t position, size_t at) {
    const Function *f = s.loans->function;
    const Binding *b = &f->params[slot - 1];
    const ResultOrigin origin = result_origin(s, at);
    if (origin == BY_CAPTURE) {
        return slot == 1 && (position || !reference(b->type)) ? TIE_OUTLIVES : TIE_NONE;
    }
    if (origin != WRITTEN || (f->enclosing && slot == 1)) {
        return TIE_NONE;
    }
    const Function *declaration = s.contract.declaration;
    const Type declared = declaration ? declaration->params[slot - 1].type : b->type;
    return source_tie(b, declared, b->type, position, region_info(f->result, at));
}

static void promised(Signature s) {
    Loans *loans = s.loans;
    const Function *f = loans->function;
    if (s.contract.declaration) {
        assume_contract(loans, s.contract);
    }
    const LocalInfo *out = loans->locals;
    for (size_t i = 0; i <= f->arity; ++i) {
        const LocalInfo *local = &loans->locals[i];
        for (size_t j = 0; j < local->count; ++j) {
            Lifetime *longer = &local->regions[j];
            if (i) {
                for (size_t pos = 0; pos < out->count; ++pos) {
                    const Tie tie = permitted(s, i, j, pos);
                    if (tie != TIE_NONE) {
                        relate(loans, longer, &out->regions[pos], tie == TIE_SAME, NULL);
                    }
                }
            }
        }
    }
}

// Adds what `start` is promised to outlive, and itself, to what the search `search` knows.
static void know(size_t search, Lifetime *start) {
    if (start->known == search) {
        return;
    }
    Lifetime *tail = start;
    start->known = search;
    start->next = NULL;
    for (Lifetime *p = start; p; p = p->next) {
        for (const Constraint *link = p->guarantees; link; link = link->next) {
            Lifetime *to = link->shorter;
            if (to->known != search) {
                to->known = search;
                to->next = NULL;
                tail->next = to;
                tail = to;
            }
        }
    }
}
static size_t follow_guarantees(Loans *loans, Lifetime *start) {
    const size_t search = ++loans->searches;
    know(search, start);
    return search;
}

static const char *result_rule(Signature s, size_t position, const Parameter *hidden) {
    const Function *f = s.loans->function;
    const ResultOrigin source = result_origin(s, position);
    if (source == BY_ASSOCIATION || source == BY_PARAMETER) {
        if (hidden) {
            return "`, and the trait's signature, which a caller goes by, does not show that";
        }
        return source == BY_ASSOCIATION ? "`, and a trait's associated type depends on what `self` "
                                          "and the trait's arguments refer to alone"
                                        : "`, and what a result holds of a type parameter comes "
                                          "from the values given of that type alone";
    }
    if (source == BY_CAPTURE) {
        return "`, and what a closure gives for a type parameter holds no reference that a call "
               "lends it";
    }
    if (f->enclosing) {
        return "`, and a closure's result depends on what its `fn` type says alone";
    }
    const Node *from = child(f->node, R_FROM);
    if (from) {
        return from->kind == N_STATIC
                   ? "`, and `from static` says that it refers to nothing lent"
                   : "`, and a result with a `from` depends on what that names alone";
    }
    if (operation(f)) {
        return "`, and an operation's result depends on its one other parameter that holds a "
               "reference";
    }
    const char *unless = ", unless `from` after its type names others";
    if (has_receiver(f)) {
        assert(f->params);
        const char *rule = reference(f->params[0].type)
                               ? "`, and a method's result depends on `self` alone"
                               : "`, and the result of a method that takes `self` by value depends "
                                 "on what that refers to alone";
        return combine(s.loans->arena, rule, unless, "");
    }
    for (size_t i = 0; i < f->arity; ++i) {
        assert(f->params);
        if (f->params[i].source != NO_BORROW) {
            return combine(
                s.loans->arena,
                "`, and a function's result depends on its one parameter that holds a reference",
                unless, "");
        }
    }
    return combine(s.loans->arena,
                   "`, and a result with no parameter that holds a reference refers to the "
                   "program's constant data alone",
                   unless, "");
}

static const Binding *capture(Loans *loans, const Lifetime *region, const Lifetime *shorter) {
    const Type env = loans->locals[1].local->type;
    const Record *r = record_of(without_reference(env));
    size_t pos = reference(env) ? 1U : 0U;
    for (size_t j = 0; j < r->count; ++j) {
        const Member *field = &r->members[j];
        const size_t end = pos + region_count(field->type);
        if (region->position >= pos && region->position < end) {
            return field->capture;
        }
        pos = end;
    }
    for (const Lifetime *p = shorter; p && p != region; p = p->via) {
        const Instruction *i = p->blame;
        if (!i || i->kind != ADDRESS || i->args[0].slot != 1) {
            continue;
        }
        for (const Projection *q = i->args[0].field; q; q = q->parent) {
            if (q->kind == FIELD_PATH && q->member->capture) {
                return q->member->capture;
            }
        }
    }
    return &loans->function->params[0];
}

static const Binding *holder(Loans *loans, const Lifetime *region, const Lifetime *shorter) {
    if (region->slot == 1 && loans->function->enclosing) {
        return capture(loans, region, shorter);
    }
    return region->slot ? &loans->function->params[region->slot - 1] : NULL;
}

static const char *name_of(Loans *loans, const Binding *b) {
    const Function *f = loans->function;
    if (b->effect) {
        return b->effect->item->name;
    }
    if (b->function == f && f->enclosing && f->node->kind == N_CLOSURE && b->slot > 1 &&
        !strcmp(b->name, "_")) {
        const Node *p = child(f->node, R_PARAMS);
        for (size_t i = 2; i < b->slot && p; ++i) {
            p = p->next;
        }
        if (p) {
            const Span span = span_of(required(p, R_PATTERN));
            return copy_text(loans->arena, span_text(loans->syntax, span));
        }
    }
    return b->name;
}

// What gives the value to the place on the last step of the way found to `shorter`: a step by what
// holds of any value of a type gives nothing.
static const Instruction *last_step(const Lifetime *shorter) {
    while (!shorter->blame) {
        shorter = shorter->via;
    }
    return shorter->blame;
}
static const Instruction *first_step(const Lifetime *shorter) {
    const Instruction *first = NULL;
    for (const Lifetime *p = shorter; p; p = p->via) {
        first = p->blame ? p->blame : first;
    }
    assert(first);
    return first;
}

typedef struct Violation Violation;
struct Violation {
    const Binding *from, *owner;
    const Parameter *hidden;
    const Node *at;
    bool constant;
    Violation *next;
};

static void violation(Signature s, Violation **prior, const Lifetime *longer,
                      const Lifetime *shorter, const Parameter *hidden) {
    Loans *loans = s.loans;
    const bool constant = shorter == &loans->constant;
    const Binding *from = hidden ? NULL : holder(loans, longer, shorter);
    const Binding *owner = constant ? NULL : holder(loans, shorter, shorter);
    const Instruction *at = last_step(shorter);
    const Node *node = at->at ? at->at->node : loans->function->body->node;
    for (const Violation *p = *prior; p; p = p->next) {
        if (p->constant == constant &&
            (constant ? p->at == node
                      : (p->from == from && p->owner == owner && p->hidden == hidden))) {
            return;
        }
        if (hidden && owner && p->owner && p->at == node) {
            return;
        }
    }
    Violation *v = NEW(loans->arena, Violation, 1);
    *v = (Violation){.from = from,
                     .owner = owner,
                     .hidden = hidden,
                     .at = node,
                     .constant = constant,
                     .next = *prior};
    *prior = v;
    const char *name = hidden ? hidden->name : name_of(loans, from);
    const char *message = NULL;
    if (constant) {
        message = combine(loans->arena, "a reference from `", name,
                          "` is given for a type that an `impl` gives as one to constant data");
    } else if (!owner) {
        message = combine(loans->arena, "the result refers to `", name,
                          result_rule(s, shorter->position, hidden));
    } else {
        const char *start =
            combine(loans->arena, "a reference from `", name, "` is stored in what `");
        const char *why =
            loans->function->enclosing
                ? "` reaches, which no `fn` type can show: the closure returns a new value instead"
                : "` reaches, which no signature can show: the function returns a new value "
                  "instead";
        message = combine(loans->arena, start, name_of(loans, owner), why);
    }
    diagnose(loans->syntax, (Problem){.span = span_of(node), .text = message});
}

// Whether a caller, by the signature it knows, hands over a value of the parameter. A closure is
// part of the function it is written in, whose own signature says it.
static bool handed(Signature s, const Parameter *parameter) {
    const Function *f = s.loans->function;
    const Contract contract = s.contract;
    if (!contract.declaration) {
        return handed_parameter(f->enclosing ? f->enclosing : f, parameter);
    }
    for (size_t i = 0; i < contract.arguments.count; ++i) {
        if (handed_parameter(contract.declaration, contract.arguments.params[i]) &&
            holds_parameter(contract.arguments.args[i].type, parameter)) {
            return true;
        }
    }
    return false;
}

// Whether a caller holds the region to what a value of the parameter refers to: behind a `dyn` or a
// `fn` that the signature writes, where it hands such a value over, or gets one back; and in a
// result whose sources hold one.
static bool caller_holds(Signature s, const Lifetime *shorter, const Parameter *parameter) {
    Loans *loans = s.loans;
    const Function *f = loans->function;
    const Type type = loans->locals[shorter->slot].local->type;
    const Function *declaration = s.contract.declaration;
    if (declaration) {
        const Type declared =
            shorter->slot ? declaration->params[shorter->slot - 1].type : declaration->result;
        const SourceRegion source = declared_region(declared, type, shorter->position);
        if (source.parameter || source.position == SIZE_MAX) {
            return false;
        }
    }
    if (region_info(type, shorter->position).hides) {
        return !shorter->slot || handed(s, parameter);
    }
    if (shorter->slot) {
        return false;
    }
    const bool captured = result_origin(s, shorter->position) == BY_CAPTURE;
    for (size_t i = 0; i < f->arity; ++i) {
        const Binding *b = &f->params[i];
        if ((captured ? !i : b->source != NO_BORROW) && holds_parameter(b->type, parameter)) {
            return true;
        }
    }
    return false;
}

// What a region of the signature is to the body the closure is written in, which knows those of
// what it captured, and of what each call gives it, and it gives, for a type parameter of its `fn`.
static bool of_closure(Signature s, const Lifetime *region, ClosureRegion *of) {
    const Function *f = s.loans->function;
    if (!f->enclosing) {
        return false;
    }
    if (region->slot == 1) {
        const size_t first = reference(f->params[0].type) ? 1U : 0U;
        if (region->position < first) {
            return false;
        }
        *of = (ClosureRegion){.kind = CAPTURED_REGION, .position = region->position - first};
        return true;
    }
    if (f->callable.kind != FUNCTION_TYPE) {
        return false;
    }
    // A `fn` has the regions of its result first, then those of its parameters.
    size_t position = region->position;
    if (region->slot) {
        position += region_count(f->result);
        for (size_t i = 1; i + 1 < region->slot; ++i) {
            position += region_count(f->params[i].type);
        }
    }
    *of = (ClosureRegion){.kind = GIVEN_REGION, .position = position};
    return given_region(signature_of(f->callable), position);
}

// How the regions of a closure that the body it is written in knows are related is held to where
// the closure is made: that the last search, `found`, met one is known, and what follows from it.
static void know_of_closure(Signature s, size_t known, size_t found) {
    Loans *loans = s.loans;
    for (size_t i = 0; i <= loans->function->arity; ++i) {
        const LocalInfo *local = &loans->locals[i];
        for (size_t j = 0; j < local->count; ++j) {
            ClosureRegion of = {.position = SIZE_MAX};
            if (local->regions[j].visited == found && of_closure(s, &local->regions[j], &of)) {
                know(known, &local->regions[j]);
            }
        }
    }
}

static void check_hidden(Signature s, Violation **prior, ParamRegion p) {
    if (!p.region->first) {
        return;
    }
    Loans *loans = s.loans;
    const size_t found = reach(loans, p.region, NULL);
    // What a closure hides is told of where the closure is made.
    if (loans->constant.visited == found && !loans->function->enclosing) {
        violation(s, prior, p.region, &loans->constant, p.parameter);
        return;
    }
    const size_t known = ++loans->searches;
    for (size_t i = 0; i <= loans->function->arity; ++i) {
        const LocalInfo *local = &loans->locals[i];
        for (size_t j = 0; j < local->count; ++j) {
            Lifetime *region = &local->regions[j];
            ClosureRegion of = {.position = SIZE_MAX};
            if (region->visited == found &&
                (of_closure(s, region, &of) || caller_holds(s, region, p.parameter))) {
                know(known, region);
            }
        }
    }
    for (size_t i = 0; i <= loans->function->arity; ++i) {
        const LocalInfo *local = &loans->locals[i];
        for (size_t j = local->count; j-- > 0;) {
            const Lifetime *region = &local->regions[j];
            if (region->visited == found && region->known != known) {
                violation(s, prior, p.region, region, p.parameter);
                return;
            }
        }
    }
}

typedef struct {
    Signature signature;
    Arena *scratch;
    ClosureTie *ties;
} ClosureTies;
static void tie(ClosureTies *t, ClosureRegion longer, ClosureRegion shorter) {
    const ClosureTie *next = t->ties;
    t->ties = NEW(t->scratch, ClosureTie, 1);
    *t->ties = (ClosureTie){.longer = longer, .shorter = shorter, .next = next};
}
static void tie_region(ClosureTies *t, Lifetime *longer, ClosureRegion of) {
    Loans *loans = t->signature.loans;
    if (!longer->first) {
        return;
    }
    const size_t found = reach(loans, longer, NULL);
    if (loans->constant.visited == found) {
        tie(t, of, (ClosureRegion){.kind = CONSTANT_REGION});
    }
    for (size_t i = 0; i <= loans->function->arity; ++i) {
        for (size_t j = 0; j < loans->locals[i].count; ++j) {
            const Lifetime *shorter = &loans->locals[i].regions[j];
            ClosureRegion to = {.position = SIZE_MAX};
            if (shorter == longer || shorter->visited != found ||
                !of_closure(t->signature, shorter, &to)) {
                continue;
            }
            tie(t, of, to);
        }
    }
}

// How the closure relates its regions, and what it hides there, for the body it is written in: that
// one says what each is of, and its signature has to show it.
const ClosureTie *given_ties(Loans *loans, Arena *scratch) {
    ClosureTies t = {.signature = {.loans = loans, .contract = body_contract(loans->function)},
                     .scratch = scratch};
    for (size_t i = 0; i <= loans->function->arity; ++i) {
        for (size_t j = 0; j < loans->locals[i].count; ++j) {
            Lifetime *region = &loans->locals[i].regions[j];
            ClosureRegion of = {.position = SIZE_MAX};
            if (of_closure(t.signature, region, &of)) {
                tie_region(&t, region, of);
            }
        }
    }
    for (size_t i = 0; i < loans->param_count; ++i) {
        tie_region(&t, loans->params[i].region,
                   (ClosureRegion){.kind = PARAM_REGION, .position = i});
    }
    return t.ties;
}

typedef struct Reached Reached;
struct Reached {
    const Lifetime *region;
    const Binding *owner;
    const Reached *next;
};
// Tells of a region of the result through which a caller could store a shorter reference in what it
// reaches.
static void result_reaches(Signature s, const Violation *told, const Reached **prior,
                           const Lifetime *shorter) {
    Loans *loans = s.loans;
    const bool constant = shorter == &loans->constant;
    const Binding *owner = constant ? NULL : holder(loans, shorter, shorter);
    // What is wrong with the same parameter already says more.
    for (const Violation *p = told; p; p = p->next) {
        if (owner && !p->hidden && !p->constant && (p->from == owner || p->owner == owner)) {
            return;
        }
    }
    for (const Reached *p = *prior; p; p = p->next) {
        if (p->owner == owner && (p->region == &loans->constant) == constant) {
            return;
        }
    }
    Reached *reached = NEW(loans->arena, Reached, 1);
    *reached = (Reached){.region = shorter, .owner = owner, .next = *prior};
    *prior = reached;
    const char *text =
        "two parts of the result reach the same reference, through which a caller could "
        "store a shorter one for the other, and no signature can show that";
    if (constant) {
        text = "the result reaches constant data, through which a caller could store a shorter "
               "reference there, and no signature can show that";
    } else if (owner) {
        text =
            combine(loans->arena, "the result reaches what `", name_of(loans, owner),
                    "` holds, through which a caller could store a shorter reference there, and no "
                    "signature can show that");
    }
    const Instruction *first = first_step(shorter);
    const Node *node = first->at ? first->at->node : loans->function->body->node;
    diagnose(loans->syntax, (Problem){.span = span_of(node), .text = text});
}

static void check_result(Signature s, const Violation *told) {
    Loans *loans = s.loans;
    const LocalInfo *out = loans->locals;
    const Reached *prior = NULL;
    for (size_t j = 0; j < out->count; ++j) {
        Lifetime *longer = &out->regions[j];
        const ResultOrigin origin = result_origin(s, j);
        if (!longer->first || origin == BY_PARAMETER || origin == BY_ASSOCIATION) {
            continue;
        }
        const size_t known = follow_guarantees(loans, longer);
        if (loans->constant.known == known) {
            continue;
        }
        const size_t found = reach(loans, longer, NULL);
        if (origin == BY_CAPTURE) {
            know_of_closure(s, known, found);
        } else if (loans->constant.visited == found) {
            result_reaches(s, told, &prior, &loans->constant);
        }
        for (size_t k = 0; k <= loans->function->arity; ++k) {
            const LocalInfo *local = &loans->locals[k];
            for (size_t pos = local->count; pos-- > 0;) {
                Lifetime *shorter = &local->regions[pos];
                if (shorter->visited == found && shorter->known != known) {
                    result_reaches(s, told, &prior, shorter);
                    know(known, shorter);
                }
            }
        }
    }
}

void check_signature(Loans *loans) {
    const Function *f = loans->function;
    Signature s = {.loans = loans, .contract = body_contract(f)};
    promised(s);
    Violation *prior = NULL;
    for (size_t i = 1; i <= f->arity; ++i) {
        const LocalInfo *param = &loans->locals[i];
        for (size_t j = 0; j < param->count; ++j) {
            Lifetime *longer = &param->regions[j];
            if (!longer->first) {
                continue;
            }
            const size_t known = follow_guarantees(loans, longer);
            if (loans->constant.known == known) {
                continue;
            }
            const size_t found = reach(loans, longer, NULL);
            ClosureRegion of = {.position = SIZE_MAX};
            if (of_closure(s, longer, &of)) {
                know_of_closure(s, known, found);
            } else if (loans->constant.visited == found) {
                violation(s, &prior, longer, &loans->constant, NULL);
            }
            for (size_t k = f->unheld ? 1 : 0; k <= f->arity; ++k) {
                const LocalInfo *local = &loans->locals[k];
                // From the inside, as what outlives a region outlives those around it.
                for (size_t pos = local->count; pos-- > 0;) {
                    Lifetime *shorter = &local->regions[pos];
                    if (shorter->visited == found && shorter->known != known) {
                        violation(s, &prior, longer, shorter, NULL);
                        know(known, shorter);
                    }
                }
            }
        }
    }
    for (size_t i = 0; i < loans->param_count; ++i) {
        check_hidden(s, &prior, loans->params[i]);
    }
    check_result(s, prior);
}
