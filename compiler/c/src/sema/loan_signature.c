#include "effects.h"
#include "loans.h"
#include "same_regions.h"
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

static bool permits(const Function *f, size_t slot, size_t position, ResultOrigin source) {
    const Binding *b = &f->params[slot - 1];
    if (source == BY_CAPTURE) {
        return slot == 1 && (position || !reference(b->type));
    }
    if (source != WRITTEN || (f->enclosing && slot == 1) || b->source == NO_BORROW) {
        return false;
    }
    if (!reference(b->type)) {
        return true;
    }
    return b->source == BORROW_PARAM ? position == 0 : position != 0;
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
            const RegionInfo info = region_info(local->local->type, j);
            if (info.outer != SIZE_MAX) {
                add_constraint(loans, longer, &local->regions[info.outer], NULL);
            }
            if (i) {
                for (size_t pos = 0; pos < out->count; ++pos) {
                    if (permits(f, i, j, result_origin(s, pos))) {
                        add_constraint(loans, longer, &out->regions[pos], NULL);
                    }
                }
            }
        }
    }
}

static void follow_guarantees(Lifetime *start) {
    Lifetime *tail = start;
    start->known = start;
    start->next = NULL;
    for (Lifetime *p = start; p; p = p->next) {
        for (const Constraint *link = p->guarantees; link; link = link->next) {
            Lifetime *to = link->shorter;
            if (to->known != start) {
                to->known = start;
                to->next = NULL;
                tail->next = to;
                tail = to;
            }
        }
    }
}

static const char *result_rule(Signature s, size_t position, const Parameter *hidden,
                               const Binding *from_binding) {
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
        return "`, and what a closure gives for a type parameter depends on what it captures by "
               "reference alone";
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
    const char *unless = from_binding && from_binding->effect && from_binding->effect->exclusive
                             ? ""
                             : ", unless `from` after its type names others";
    if (has_receiver(f)) {
        const char *rule = reference(f->params[0].type)
                               ? "`, and a method's result depends on `self` alone"
                               : "`, and the result of a method that takes `self` by value depends "
                                 "on what that refers to alone";
        return combine(s.loans->arena, rule, unless, "");
    }
    for (size_t i = 0; i < f->arity; ++i) {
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
    const Instruction *at = shorter->blame;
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
                          result_rule(s, shorter->position, hidden, from));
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

static bool may_hide(Signature s, const Lifetime *shorter, ParamRegions p) {
    Loans *loans = s.loans;
    const Type type = loans->locals[shorter->slot].local->type;
    const bool hides = region_info(type, shorter->position).hides;
    if (shorter->slot) {
        return hides && !p.lent;
    }
    const ResultOrigin origin = result_origin(s, shorter->position);
    if (hides || origin == BY_PARAMETER || origin == BY_ASSOCIATION) {
        return hides;
    }
    const Function *f = loans->function;
    for (size_t i = 0; i < f->arity; ++i) {
        const Binding *b = &f->params[i];
        if ((origin == BY_CAPTURE ? !i : b->source != NO_BORROW) &&
            holds_parameter(b->type, p.parameter)) {
            return true;
        }
    }
    return false;
}

static void check_hidden(Signature s, Violation **prior, ParamRegions p, Lifetime *longer) {
    if (!longer || !longer->first) {
        return;
    }
    Loans *loans = s.loans;
    reach(longer, NULL);
    if (loans->constant.visited == longer) {
        violation(s, prior, longer, &loans->constant, p.parameter);
        return;
    }
    for (size_t i = longer == p.lent ? 1U : 0U; i <= loans->function->arity; ++i) {
        const LocalInfo *local = &loans->locals[i];
        for (size_t j = 0; j < local->count; ++j) {
            const Lifetime *region = &local->regions[j];
            if (region->visited == longer && (longer == p.lent || !may_hide(s, region, p))) {
                violation(s, prior, longer, region, p.parameter);
                return;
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
            follow_guarantees(longer);
            if (loans->constant.known == longer) {
                continue;
            }
            reach(longer, NULL);
            if (loans->constant.visited == longer) {
                violation(s, &prior, longer, &loans->constant, NULL);
            }
            for (size_t k = 0; k <= f->arity; ++k) {
                const LocalInfo *local = &loans->locals[k];
                for (size_t pos = 0; pos < local->count; ++pos) {
                    const Lifetime *shorter = &local->regions[pos];
                    if (shorter->visited == longer && shorter->known != longer) {
                        violation(s, &prior, longer, shorter, NULL);
                    }
                }
            }
        }
    }
    for (size_t i = 0; i < loans->param_count; ++i) {
        const ParamRegions p = loans->params[i];
        check_hidden(s, &prior, p, p.lent);
        check_hidden(s, &prior, p, p.taken);
    }
}
