#include "sources.h"
#include "base/arena.h"
#include "checker.h"
#include "sema/check/effects.h"
#include "sema/check/expr.h"
#include "sema/check/methods.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/regions.h"
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

bool several_sources(Checker *c, const Function *f) {
    if (child(f->node, R_FROM)) {
        return false;
    }
    size_t candidates = 0;
    for (size_t i = 0; i < f->arity; ++i) {
        const Binding *b = &f->params[i];
        candidates += b->source != NO_BORROW && surely_refers(b->type);
    }
    if (candidates <= 1) {
        return false;
    }
    Buffer message = {.arena = c->arena};
    write_string(&message, "the result may borrow from ");
    Note *notes = NEW(c->arena, Note, candidates);
    size_t count = 0;
    const Node *param = child(f->node, R_PARAMS);
    for (size_t i = 0; param; ++i, param = param->next) {
        const Binding *b = &f->params[i];
        if (b->source == NO_BORROW || !surely_refers(b->type)) {
            continue;
        }
        if (count) {
            write_string(&message, count + 1 == candidates ? " or " : ", ");
        }
        repeat(&message, '`', 1);
        const Span span = f->node->kind == N_FN_TYPE ? span_of(param) : b->at->span;
        write_string(&message, copy_text(c->arena, span_text(c->syntax, span)));
        repeat(&message, '`', 1);
        notes[count++] =
            (Note){.file = &c->syntax->file, .span = span, .text = "one that it may borrow from"};
    }
    write_string(&message, ": `from` after its type says which");
    repeat(&message, 0, 1);
    diagnose(c->syntax, (Problem){.span = span_of(required(f->node, R_RET)),
                                  .text = message.data,
                                  .note_file = &c->syntax->file,
                                  .note_span = notes[0].span,
                                  .more_notes = notes + 1,
                                  .note_count = count - 1,
                                  .note = notes[0].text});
    return true;
}
static bool set_source(Checker *c, const Function *f, const Node *source) {
    const bool inner = source->kind == N_INNER;
    const Token *name = inner ? required(source, R_PARAM)->first : source->first;
    const Text id = spelling(c->syntax, name);
    const Node *param = child(f->node, R_PARAMS);
    Binding *b = NULL;
    for (size_t i = 0; i < f->arity; i++) {
        Binding *candidate = &f->params[i];
        if ((candidate->effect || f->node->kind != N_FN_TYPE ||
             (param && param->kind == N_PARAM)) &&
            equals(id, candidate->name)) {
            if (b) {
                b = NULL;
                break;
            }
            b = candidate;
            if (!b->effect) {
                break;
            }
        }
        if (param) {
            param = param->next;
        }
    }
    if (b) {
        if (b->from) {
            const char *label = inner ? combine(c->arena, "inner(", b->name, ")") : b->name;
            diagnose(c->syntax,
                     (Problem){.span = span_of(source),
                               .text = combine(c->arena, "`", label, "` is written twice"),
                               .note_file = &c->syntax->file,
                               .note_span = span_of(b->from),
                               .note = "the first is here"});
            return false;
        }
        const bool self = b == f->params && has_receiver(f);
        if (b->effect && inner) {
            check_error(c, source,
                        combine(c->arena, "`inner` names what a parameter refers to, and `",
                                b->name, "` is an effect"));
            return false;
        }
        if (self && operation(f)) {
            check_error(c, source,
                        "an operation's result borrows nothing from the implementation, which "
                        "whoever calls it does not know");
            return false;
        }
        if (inner && b->type.kind != UNKNOWN && !reference(b->type)) {
            check_error(
                c, source,
                combine(c->arena, "`", b->name,
                        "` is given by value, and lends what it refers to with no `inner`"));
            return false;
        }
        b->source = inner ? BORROW_INNER : BORROW_PARAM;
        b->from = source;
        return true;
    }
    for (const Node *use = child(f->node, R_EFFECTS); use; use = use->next) {
        if (!set_named(c->module, use) && equals(id, token_text(c->syntax, use->last))) {
            // The effect of this name is told of where the list of them is read.
            return false;
        }
    }
    check_error(c, source,
                combine(c->arena, "the function has no parameter `", copy_text(c->arena, id), "`"));
    return false;
}
static void from_error(Checker *c, const Node *from, const char *text) {
    Span span = span_of(from);
    while (from->next) {
        from = from->next;
    }
    span.end = span_of(from).end;
    diagnose(c->syntax, (Problem){.span = span, .text = text});
}

bool named_sources(Checker *c, Function *f) {
    const Node *from = child(f->node, R_FROM);
    for (const Node *source = from; source; source = source->next) {
        if (source->kind == N_STATIC) {
            if (from->next) {
                check_error(c, source,
                            "`static` stands alone: a result that borrows from a parameter may "
                            "refer to the program's constant data as well");
                return false;
            }
        } else if (!set_source(c, f, source)) {
            return false;
        }
    }
    if (f->node->kind == N_FN_TYPE) {
        size_t i = 0;
        for (const Node *p = child(f->node, R_PARAMS); p; p = p->next, ++i) {
            if (p->kind == N_PARAM && !f->params[i].from) {
                diagnose(
                    c->syntax,
                    (Problem){
                        .span = token_of(p, R_NAME)->span,
                        .text =
                            "a parameter of a `fn` type has a name only for `from` to name it"});
                return false;
            }
        }
    }
    return true;
}

static bool lends(Checker *c, const Function *f, const Binding *b) {
    if (!b->from) {
        return true;
    }
    const Type ty = b->source == BORROW_INNER ? without_reference(b->type) : b->type;
    // What a trait's `self` holds is its impl's.
    const bool open = (f->trait || f->implementation) && b == f->params && has_receiver(f);
    if (open || in_doubt(ty) || region_count(ty) || depends_on_arguments(ty)) {
        return true;
    }
    check_error(
        c, b->from,
        combine(c->arena, "`", ty.name, "` holds no reference for the result to borrow from"));
    return false;
}

bool held_sources(Checker *c, Function *f) {
    const Node *from = child(f->node, R_FROM);
    const bool result = region_count(f->result) != 0;
    if (from && !result && !in_doubt(f->result)) {
        from_error(c, from,
                   "the type of the result writes no reference, so it borrows from nothing");
        return false;
    }
    for (size_t i = 0; i < f->arity; ++i) {
        if (!lends(c, f, &f->params[i])) {
            return false;
        }
    }
    if (!result && !from) {
        return true;
    }
    size_t candidates = 0;
    const bool receiver = has_receiver(f);
    const bool method = receiver && !operation(f);
    bool known = !in_doubt(f->result);
    for (size_t i = 0; i < f->arity; ++i) {
        Binding *b = &f->params[i];
        const bool meant =
            result && (method ? i == 0 : !b->effect && (i || !receiver) && region_count(b->type));
        candidates += meant;
        known = known && !in_doubt(b->type);
        if (!from) {
            b->source = meant ? BORROW_PARAM : NO_BORROW;
        } else if (b->source != (meant ? BORROW_PARAM : NO_BORROW)) {
            known = false;
        }
    }
    if (from && candidates <= 1 && known) {
        from_error(c, from, "a result with no `from` borrows from the same, so none is written");
        return false;
    }
    if (!f->implementation && candidates > 1) {
        (void)several_sources(c, f);
    }
    return true;
}

void settle_sources(Checked *checked) {
    for (Function *f = checked->open_fns.first; f; f = f->next_open) {
        f->open = NULL;
        if (f->written) {
            for (size_t i = 0; i < f->arity; ++i) {
                f->params[i].source = f->written->params[i].source;
            }
            signature_regions(checked->program->arena, f->written, f);
            continue;
        }
        Checker state = {.checked = checked,
                         .arena = checked->program->arena,
                         .module = f->module,
                         .syntax = f->module->syntax};
        if (held_sources(&state, f)) {
            continue;
        }
        // What is wrong is told: the rule stands in its place.
        for (size_t i = 0; i < f->arity; ++i) {
            Binding *b = &f->params[i];
            const bool holds = !b->effect && region_count(f->result) && region_count(b->type);
            b->source = holds ? BORROW_PARAM : NO_BORROW;
        }
    }
}
