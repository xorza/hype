#include "effects.h"
#include <string.h>

static void ambiguous(Checker *c, const Function *f, size_t candidates) {
    Buffer message = {.arena = c->arena};
    write_string(&message, "the result may borrow from ");
    Note *notes = NEW(c->arena, Note, candidates);
    size_t count = 0;
    for (size_t i = 0; i < f->arity; ++i) {
        const Binding *b = &f->params[i];
        if (b->effect || (!i && operation(f)) || !holds_reference(b->type)) {
            continue;
        }
        if (count) {
            write_string(&message, count + 1 == candidates ? " or " : ", ");
        }
        repeat(&message, '`', 1);
        write_string(&message, b->name);
        repeat(&message, '`', 1);
        notes[count++] = (Note){&c->syntax->file, b->at->span, "one that it may borrow from"};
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
}
static bool set_source(Checker *c, const Function *f, const Node *source) {
    const bool inner = source->kind == N_INNER;
    const Token *name = inner ? required(source, R_PARAM)->first : source->first;
    const Text id = spelling(c->syntax, name);
    for (size_t i = 0; i < f->arity; ++i) {
        Binding *b = &f->params[i];
        if (!equals(id, b->name)) {
            continue;
        }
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
        if (inner && !reference(b->type)) {
            check_error(
                c, source,
                combine(c->arena, "`", b->name,
                        "` is given by value, and lends what it refers to with no `inner`"));
            return false;
        }
        const Type ty = inner ? *b->type.element : b->type;
        if (!holds_reference(ty) && !depends_on_arguments(ty) &&
            !(f->trait && !i && has_receiver(f))) {
            check_error(c, source,
                        combine(c->arena, "`", ty.name,
                                "` holds no reference for the result to borrow from"));
            return false;
        }
        b->source = inner ? BORROW_INNER : BORROW_PARAM;
        b->from = source;
        return true;
    }
    check_error(c, source,
                combine(c->arena, "the function has no parameter `", copy_text(c->arena, id), "`"));
    return false;
}
void result_sources(Checker *c, Function *f) {
    const Node *from = child(f->node, R_FROM);
    if (!holds_reference(f->result)) {
        if (from && f->result.kind != UNKNOWN) {
            check_error(c, from,
                        "the type of the result writes no reference, so it borrows from nothing");
        }
        return;
    }
    size_t candidates = 0;
    Binding *only = NULL;
    if (has_receiver(f) && !operation(f)) {
        candidates = 1;
        only = &f->params[0];
    } else {
        for (size_t i = 0; i < f->arity; i++) {
            if (!f->params[i].effect && (i || !operation(f)) &&
                holds_reference(f->params[i].type)) {
                ++candidates;
                only = &f->params[i];
            }
        }
    }
    if (!from) {
        if (candidates > 1) {
            ambiguous(c, f, candidates);
        } else if (only) {
            only->source = BORROW_PARAM;
        }
        return;
    }
    bool valid = true;
    for (const Node *source = from; source; source = source->next) {
        if (source->kind == N_STATIC) {
            if (from->next) {
                check_error(c, source,
                            "`static` stands alone: a result that borrows from a parameter may "
                            "refer to the program's constant data as well");
                return;
            }
        } else if (!set_source(c, f, source)) {
            valid = false;
        }
    }
    if (valid && !from->next &&
        ((!candidates && from->kind == N_STATIC) ||
         (candidates == 1 && only->source == BORROW_PARAM))) {
        check_error(c, from, "a result with no `from` borrows from the same, so none is written");
    }
}
