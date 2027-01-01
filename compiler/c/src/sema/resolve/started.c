#include "started.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "checker.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <stdbool.h>
#include <stddef.h>

static void tell_start(Checker *c, Span at, const char *text) {
    diagnose(c->syntax, (Problem){.span = at, .text = text});
}
const char *calls_started(Arena *arena, const Function *f) {
    return COMBINE(arena, "a dispatch starts `", f->name,
                   "`, and nothing calls it: its name is the value that a pipeline is made of");
}
static bool is_given(Type type) {
    return is_lang(type, LI_GPU_THREAD) || is_lang(type, LI_GPU_SUBGROUP) ||
           is_lang(type, LI_GPU_GROUP) || is_lang(type, LI_GPU_FIXED);
}
void hold_started(Checker *c, Function *f, const Constant *marker) {
    const Span at = marker->item->at->span;
    if (!f || stage_of(f) != V_GPU) {
        tell_start(c, at, "a dispatch starts a `gpu fn`, and this is none");
        return;
    }
    if (f->unread_signature) {
        return;
    }
    f->is_started = true;
    if (f->owner.name || f->trait) {
        tell_start(c, at,
                   "a dispatch starts a function of a module, whose name is a value: this is one "
                   "of a type or of a trait");
    }
    const unsigned char *sides = (const unsigned char *)c->checked->constants.data + marker->offset;
    if (!read_bits(sides, 4) || !read_bits(sides + 4, 4) || !read_bits(sides + 8, 4)) {
        tell_start(c, at, "a group has a thread along each side, so no side is 0");
    }
    const Node *ret = child_if_any(f->node, R_RET);
    if (ret && f->result.kind != UNKNOWN) {
        tell_start(c, span_of(ret),
                   "nothing takes the result of what a dispatch starts: it writes what it finds to "
                   "the GPU's memory");
    }
    static const char root[] =
        "the first parameter of what a dispatch starts is the root: a struct, by value";
    if (!written_arity(f)) {
        tell_start(c, token_of(f->node, R_NAME)->span, root);
    }
    bool has_fixed = false;
    for (size_t i = 0; i < written_arity(f); ++i) {
        const Type type = f->params[i].type;
        if (i && is_lang(type, LI_GPU_FIXED)) {
            if (has_fixed) {
                tell_start(c, f->params[i].at->span,
                           "one `Fixed` holds all that is set as the pipeline is made, and this is "
                           "the second");
            }
            has_fixed = true;
            continue;
        }
        if (type.kind == UNKNOWN ||
            (i ? is_given(type) : type.kind == STRUCT_TYPE && !is_given(type))) {
            continue;
        }
        tell_start(c, f->params[i].at->span,
                   i ? "nothing gives this parameter: after the root, what a dispatch starts takes "
                       "a `Thread`, a `Subgroup`, a `Group` or one `Fixed`"
                     : root);
    }
}
