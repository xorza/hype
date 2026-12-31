#include "loan_withs.h"
#include "base/arena.h"
#include "loans.h"
#include "sema/check/effects.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/effect_holds.h"
#include "sema/types/regions.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

typedef struct Via Via;
struct Via {
    const Lifetime *region;
    Via *next;
};

typedef struct Call Call;
struct Call {
    const Node *at;
    Via *via;
    bool parameter;
    Call *next;
};

typedef struct Outside Outside;
struct Outside {
    const Trait *effect;
    Call *calls;
    const bool *holders;
    Outside *next;
};

typedef struct {
    Loans *loans;
    Arena *scratch;
    Outside *outside;
    ClosureUse *found, *told;
} Withs;

static bool permitted(const Function *f, const Trait *effect) {
    return !f->enclosing && declares_effect(f, effect);
}

static void through(Withs *w, Call *call, const Lifetime *region) {
    if (region && region != &w->loans->constant) {
        Via *v = NEW(w->scratch, Via, 1);
        *v = (Via){.region = region, .next = call->via};
        call->via = v;
    }
}

static void remember(Withs *w, const Trait *effect, Call call) {
    if (!call.via && !call.parameter) {
        return;
    }
    Outside *o = w->outside;
    while (o && o->effect != effect) {
        o = o->next;
    }
    if (!o) {
        o = NEW(w->scratch, Outside, 1);
        *o = (Outside){.effect = effect, .next = w->outside};
        w->outside = o;
    }
    call.next = o->calls;
    o->calls = NEW(w->scratch, Call, 1);
    *o->calls = call;
}

static void asking(Withs *w, const Instruction *i, const Trait *effect, size_t start, size_t end) {
    Loans *loans = w->loans;
    if (permitted(loans->function, effect)) {
        return;
    }
    Call call = {.at = i->at->node};
    assert(end <= i->data.call->arity);
    for (size_t j = start; j < end; j++) {
        const Operand arg = i->args[j];
        if (arg.slot == SIZE_MAX) {
            continue;
        }
        const EffectHold *held = effect_holds(w->scratch, loans->function, effect, arg.type);
        for (const EffectHold *h = held; h; h = h->next) {
            if (h->region == SIZE_MAX) {
                call.parameter = true;
            } else if (h->region == h->of) {
                through(w, &call, argument_lifetime(loans, arg, h->region));
            }
        }
    }
    remember(w, effect, call);
}

static void installed(Withs *w, const Installed *i) {
    Loans *loans = w->loans;
    if (!i->binding->slot) {
        return;
    }
    for (size_t j = 0; j < i->asks.count; ++j) {
        const Trait *effect = i->asks.items[j].trait;
        if (permitted(loans->function, effect)) {
            continue;
        }
        Call call = {.at = i->at};
        const Type type = i->binding->type;
        const EffectHold *held = effect_holds(w->scratch, loans->function, effect, type);
        for (const EffectHold *h = held; h; h = h->next) {
            if (h->region == SIZE_MAX) {
                call.parameter = true;
            } else if (h->region == h->of) {
                through(w, &call, &loans->locals[i->binding->slot].regions[h->region]);
            }
        }
        remember(w, effect, call);
    }
}

static void direct(Withs *w, const Instruction *i) {
    const Invocation *call = i->data.call;
    const Function *f = call->callee;
    if (operation(f)) {
        // What a `with` put in force was held to answer there.
        const Expr *of = i->at->first;
        if (of && of->kind == BINDING && of->value.binding->effect) {
            return;
        }
        const Trait *effect = is_effect(f->trait) ? f->trait : f->implementation->header.trait;
        asking(w, i, effect, 0, 1);
        return;
    }
    // A call passes the implementations in force after its written arguments.
    const size_t start = i->at->kind == CALL_FN ? 1U : 0U;
    for (size_t j = 0; j < f->effects.count; ++j) {
        asking(w, i, f->effects.items[j].trait, start, call->arity - f->effects.passed);
    }
}

static bool given_to_closure(Withs *w, const Instruction *taken, size_t position, Call *call) {
    Loans *loans = w->loans;
    bool called = false;
    for (const BasicBlock *b = loans->function->mir->blocks; b; b = b->next) {
        const Instruction *i = b->last;
        if (i->kind != INVOKE || i->at->kind != CALL_FN || i->args[0].slot != taken->dest ||
            i->args[0].field != taken->field) {
            continue;
        }
        called = true;
        loans->at = i;
        size_t offset = position;
        for (size_t j = 1; j < i->data.call->arity; j++) {
            const Operand arg = i->args[j];
            const size_t count = region_count(arg.type);
            if (offset < count) {
                through(w, call, argument_lifetime(loans, arg, offset));
                break;
            }
            offset -= count;
        }
    }
    if (called) {
        return true;
    }

    // A parameter supplied by a type argument shares a region with the writer.
    // Every other argument is chosen independently by the caller.
    loans->at = taken;
    const Type type = taken->at->type;
    const Function *signature = function_inside(type);
    assert(signature);
    const size_t given = region_count(signature->result) + position;
    for (size_t j = 0; j < signature->given_count; j++) {
        if (signature->given[j] == given) {
            const size_t index = (reference(type) ? 2U : 1U) + j;
            through(w, call, place_lifetime(loans, taken->dest, taken->field, index));
            return true;
        }
    }
    return false;
}

static bool recorded(Withs *w, ClosureUse **list, ClosureUse use) {
    for (const ClosureUse *p = *list; p; p = p->next) {
        if (p->effect == use.effect && p->at == use.at &&
            (p->kind == use.kind && p->position == use.position)) {
            return true;
        }
    }
    use.next = *list;
    *list = NEW(w->scratch, ClosureUse, 1);
    **list = use;
    return false;
}

static void needs_declaration(Withs *w, const ClosureUse *use) {
    if (recorded(w, &w->told, *use)) {
        return;
    }
    Loans *loans = w->loans;
    const char *start =
        combine(loans->arena, "the `fn` type of this closure does not declare `dyn ",
                use->effect->item->name, "`, and what `");
    const char *text = combine(loans->arena, start, use->name, "` holds may ask its caller's");
    diagnose(loans->syntax, (Problem){.span = span_of(use->at), .text = text});
}

static void closure(Withs *w, const Instruction *i) {
    const bool made = i->kind == ASSEMBLE;
    Type type = made ? i->at->type : i->args[0].type;
    if (!made && (reference(type) || pointer(type))) {
        type = *element_of(type);
    }
    if (!is_closure(type)) {
        return;
    }
    Loans *loans = w->loans;
    const Function *f = named_record(type)->closure;
    for (const ClosureUse *use = closure_facts(f)->asks; use; use = use->next) {
        Call call = {.at = use->at};
        loans->at = i;
        if (use->kind == ASK_PARAMETER) {
            call.parameter = true;
        } else if (made && use->kind == ASK_CAPTURE) {
            through(w, &call, place_lifetime(loans, i->dest, i->field, use->position));
        } else if (!made && use->kind == ASK_GIVEN &&
                   !given_to_closure(w, i, use->position, &call)) {
            needs_declaration(w, use);
        }
        if (!permitted(loans->function, use->effect)) {
            remember(w, use->effect, call);
        }
    }
}

static void found(Withs *w, const Outside *outside, const Call *call, ClosureUse use) {
    const Function *f = w->loans->function;
    use.at = call->at;
    use.effect = outside->effect;
    if (f->enclosing) {
        if (use.kind != ASK_GIVEN || !declares_effect(f, outside->effect)) {
            (void)recorded(w, &w->found, use);
        }
        return;
    }
    // What the implementation keeps, whoever puts it in force answers for: its operation has no
    // other type with a parameter.
    const bool kept = f->implementation && names_effect(&f->implementation->effects, use.effect);
    if (kept && (use.kind == ASK_PARAMETER || use.position < w->loans->locals[1].count)) {
        return;
    }

    // One diagnostic per call and effect, preferring the first named input.
    if (recorded(w, &w->told, (ClosureUse){.at = use.at, .effect = use.effect})) {
        return;
    }
    Arena *arena = w->loans->arena;
    const char *effect = outside->effect->item->name;
    const char *what =
        use.name ? combine(arena, "what `", use.name, "` holds") : "a value of a type parameter";
    const char *message = NULL;
    if (kept) {
        const char *prefix =
            combine(arena, "an implementation asks the `", effect, "` it keeps, and ");
        message = combine(arena, prefix, what, " may ask its caller's");
    } else {
        const char *name = combine(arena, "`", f->name, "` does not declare `");
        const char *prefix = combine(arena, name, effect, "`, and ");
        message = combine(arena, prefix, what, " may ask its caller's, which no `with` replaces");
    }
    diagnose(w->loans->syntax, (Problem){.span = span_of(call->at), .text = message});
}

static void trace(Withs *w, const Outside *o, Lifetime *from, ClosureUse use) {
    const size_t search = reach(w->loans, from, o->holders);
    for (const Call *call = o->calls; call; call = call->next) {
        for (const Via *v = call->via; v; v = v->next) {
            if (v->region->visited == search) {
                found(w, o, call, use);
                break;
            }
        }
    }
}

static void inputs(Withs *w, const Outside *o) {
    Loans *loans = w->loans;
    const Function *f = loans->function;
    size_t before = 0;
    for (size_t j = 0; j < f->arity - f->effects.passed; j++) {
        const Binding *b = &f->params[j];
        const LocalInfo *local = &loans->locals[j + 1];
        const bool captures = f->enclosing && !j;
        const Type type = captures ? without_reference(b->type) : b->type;
        const size_t offset = captures && reference(b->type) ? 1U : 0U;
        const EffectHold *held = effect_holds(w->scratch, f, o->effect, type);
        for (const EffectHold *h = held; h; h = h->next) {
            if (h->region == SIZE_MAX) {
                continue;
            }
            ClosureUse use = {.kind = ASK_PARAMETER};
            if (h->of != SIZE_MAX) {
                use.kind = captures ? ASK_CAPTURE : ASK_GIVEN;
                use.name = b->name;
                use.position = before + h->of;
            }
            assert(offset + h->region < local->count);
            trace(w, o, &local->regions[offset + h->region], use);
        }
        if (!captures) {
            before += local->count;
        }
    }
}

static void through_parameters(Withs *w, const Outside *o) {
    Loans *loans = w->loans;
    const Function *f = loans->function;
    const ClosureUse param = {.kind = ASK_PARAMETER};
    for (Loan *loan = loans->first; loan; loan = loan->next) {
        const Operand arg = loan->made->instruction->args[0];
        const EffectHold *held = effect_holds(w->scratch, f, o->effect, arg.type);
        for (const EffectHold *h = held; h; h = h->next) {
            if (h->region == SIZE_MAX) {
                trace(w, o, &loan->lifetime, param);
                break;
            }
        }
    }
    for (size_t j = 0; j < loans->param_count; j++) {
        trace(w, o, loans->params[j].region, param);
    }
    for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind != ERASE_TYPE || i->args[0].slot == SIZE_MAX ||
                !holds_written(f, i->args[0].type)) {
                continue;
            }
            loans->at = i;
            const size_t count = region_count(i->at->type);
            for (size_t j = 0; j < count; ++j) {
                Lifetime *hidden = place_lifetime(loans, i->dest, i->field, j);
                if (hidden && hidden != &loans->constant) {
                    trace(w, o, hidden, param);
                }
            }
        }
    }
    for (const Call *call = o->calls; call; call = call->next) {
        if (call->parameter) {
            found(w, o, call, param);
        }
    }
}

const ClosureUse *check_withs(Loans *loans, Arena *scratch) {
    const Function *f = loans->function;
    Withs w = {.loans = loans, .scratch = scratch};
    for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            loans->at = i;
            if (i->kind == INVOKE && i->at && (i->at->kind == CALL || i->at->kind == CALL_FN)) {
                direct(&w, i);
            } else if ((i->kind == ASSEMBLE || i->kind == ERASE_TYPE) && i->dest != SIZE_MAX) {
                closure(&w, i);
            }
        }
    }
    for (const Installed *i = f->installed; i; i = i->next) {
        installed(&w, i);
    }
    for (Outside *o = w.outside; o; o = o->next) {
        bool *holders = NEW(scratch, bool, f->mir->count);
        for (const Local *l = f->mir->locals; l; l = l->next) {
            holders[l->slot] = effect_holds(scratch, f, o->effect, l->type) != NULL;
        }
        o->holders = holders;
        inputs(&w, o);
        through_parameters(&w, o);
    }
    return w.found;
}
