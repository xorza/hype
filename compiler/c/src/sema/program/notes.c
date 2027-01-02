#include "notes.h"
#include "base/arena.h"
#include "checked.h"
#include "made_for.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <string.h>

// The calls that lead to an instance, the outermost first and each once, after `first` other notes.
Note *call_chain(Arena *arena, const Function *f, size_t first, size_t *count) {
    size_t depth = 0;
    for (const Function *at = f; at && at->origin && at->caller; at = at->caller) {
        ++depth;
    }
    const Function **path = (const Function **)NEW(arena, const Function *, depth);
    Note *chain = NEW(arena, Note, first + depth);
    size_t length = 0;
    for (const Function *at = f; length < depth; at = at->caller) {
        path[length++] = at;
    }
    *count = first;
    while (depth) {
        const Function *at = path[--depth];
        const Source *file = &at->caller->module->syntax->file;
        const Span span = span_of(at->called_at);
        size_t i = first;
        while (i < *count && (chain[i].file != file || chain[i].span.start != span.start ||
                              chain[i].span.end != span.end)) {
            ++i;
        }
        if (i == *count) {
            chain[(*count)++] = (Note){
                .file = file,
                .span = span,
                .text = COMBINE(arena, "an instance of `", at->origin->name, "` is made here")};
        }
    }
    return chain;
}

void note_made(const Function *f, size_t first) {
    Syntax *s = f->module->syntax;
    const Token *at = !f->origin && f->node->kind == N_FN ? token_of(f->node, R_NAME) : NULL;
    const MadeFor *turns = at ? made_for(at) : NULL;
    for (size_t i = first; turns && i < s->problems.count; ++i) {
        Problem *issue = &s->problems.items[i];
        if (!issue->warning && !issue->of_declaration) {
            *issue =
                with_note(s->arena, *issue,
                          note_at(s, at->span,
                                  COMBINE(s->arena, "found in `", f->name, "`, which a loop makes ",
                                          turns_text(s->arena, turns))));
            issue->of_declaration = true;
        }
    }
}

void note_declaration(const Function *f, size_t first) {
    note_made(f, first);
    const Syntax *s = f->module->syntax;
    for (size_t i = first; !f->origin && i < s->problems.count; ++i) {
        s->problems.items[i].of_declaration = true;
    }
}

void note_instance(const Function *f, size_t first) {
    Syntax *s = f->module->syntax;
    if (first == s->problems.count) {
        return;
    }
    size_t count = 0;
    Note *chain = call_chain(s->arena, f->caller, 1, &count);
    chain[0] = (Note){.text = COMBINE(s->arena, "found in the instance `", f->name, "`")};
    if (f->caller) {
        chain[0].file = &f->caller->module->syntax->file;
        chain[0].span = span_of(f->called_at);
    } else if (f->called_at && f->default_of) {
        chain[0].file = &f->default_of->module->syntax->file;
        chain[0].span = span_of(f->called_at);
    }
    for (size_t i = first; i < s->problems.count; ++i) {
        Problem *issue = &s->problems.items[i];
        if (issue->warning || issue->of_declaration) {
            continue;
        }
        *issue = with_notes(s->arena, *issue, chain, count);
    }
}
