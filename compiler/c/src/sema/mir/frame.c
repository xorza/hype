#include "frame.h"
#include "base/arena.h"
#include "mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/frame.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <string.h>

bool holds_room(const Mir *mir) {
    for (const Local *l = mir->locals; l; l = l->next) {
        if (names_room(l->type)) {
            return true;
        }
    }
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if (i->kind == QUERY_LAYOUT && names_room(*i->data.measured.of)) {
                return true;
            }
        }
    }
    return false;
}

// Where an error of the whole function is told: a closure has no name but that of what it is in.
static Span name_span(const Function *f) {
    while (f->enclosing) {
        f = f->enclosing;
    }
    return token_of(f->node, R_NAME)->span;
}

// Tells once for a type and a function where a value of the type is too large. What a struct of no
// arguments holds is told of where the struct is, and so is a type with an error in it.
static void require_layout(Function *f, Type type) {
    if (incomplete_layout(type)) {
        f->invalid = true;
        return;
    }
    if (layout_of(type).state != TOO_LARGE) {
        return;
    }
    f->invalid = true;
    if (told_too_large(type)) {
        return;
    }
    Syntax *s = f->module->syntax;
    const Span span = name_span(f);
    const char *text = combine(s->arena, "this function uses ", type_phrase(s->arena, type),
                               ", which is too large: a value has less than 2^63 bytes");
    for (size_t i = 0; i < s->problems.count; ++i) {
        const Problem *prior = &s->problems.items[i];
        if (prior->span.start == span.start && prior->text && !strcmp(prior->text, text)) {
            return;
        }
    }
    diagnose(s, (Problem){.span = span, .text = text});
}

static void require_path(Function *f, const Projection *path) {
    for (; path; path = path->parent) {
        const bool steps = path->kind == INDEX_PATH || path->kind == RANGE_PATH;
        require_layout(f, steps && path->container.kind == SLICE_TYPE ? *element_of(path->container)
                                                                      : path->container);
    }
}

// What is held, what is measured, what a place_of leads through, and what a pointer steps over or a
// table tells the size of. A reference that is only passed on needs no size.
void require_layouts(Function *f) {
    for (const Local *l = f->mir->locals; l; l = l->next) {
        require_layout(f, l->type);
    }
    for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            require_path(f, i->field);
            if (i->kind == QUERY_LAYOUT) {
                require_layout(f, *i->data.measured.of);
            }
            for (size_t j = 0; j < i->arg_count; ++j) {
                const Type type = i->args[j].type;
                require_path(f, i->args[j].field);
                if ((i->kind == OFFSET || i->kind == ERASE_TYPE) &&
                    (pointer(type) || reference(type))) {
                    require_layout(f, *element_of(type));
                }
            }
        }
    }
}

void prepare_frame(Function *f, Arena *arena) {
    Mir *mir = f->mir;
    mir->frame_size = 0;
    if (!mir->offsets) {
        mir->offsets = NEW(arena, size_t, mir->count + 1);
        mir->layouts = NEW(arena, Layout, mir->count);
    }
    for (const Local *l = mir->locals; l; l = l->next) {
        const Layout layout = layout_of(l->type);
        if (mir->frame_size <= INT64_MAX) {
            mir->frame_size = align_up(mir->frame_size, layout.alignment);
        }
        mir->offsets[l->slot] = mir->frame_size;
        mir->layouts[l->slot] = layout;
        if (mir->frame_size > INT64_MAX || layout.size > INT64_MAX - mir->frame_size) {
            mir->frame_size = SIZE_MAX;
        } else {
            mir->frame_size += layout.size;
        }
    }
    if (mir->frame_size <= INT64_MAX) {
        mir->frame_size = align_up(mir->frame_size, 16);
    }
    mir->offsets[mir->count] = mir->frame_size;
}
