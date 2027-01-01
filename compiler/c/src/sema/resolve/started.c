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

ShaderStage stage_said(Type type) {
    return is_lang(type, LI_GPU_COMPUTE)          ? S_COMPUTE
           : is_lang(type, LI_GPU_VERTEX_STAGE)   ? S_VERTEX
           : is_lang(type, LI_GPU_FRAGMENT_STAGE) ? S_FRAGMENT
                                                  : NOT_STARTED;
}
static const char *starter(ShaderStage stage) {
    return stage == S_COMPUTE ? "a dispatch" : "a draw";
}
static void tell_start(Checker *c, Span at, const char *text) {
    diagnose(c->syntax, (Problem){.span = at, .text = text});
}
const char *calls_started(Arena *arena, const Function *f, ShaderStage stage) {
    return COMBINE(arena, starter(stage), " starts `", f->name,
                   "`, and nothing calls it: its name is the value that a pipeline is made of");
}
// Whether `type` is one of which the GPU gives a value, and the program none.
static bool is_of_gpu(Type type) {
    return is_lang(type, LI_GPU_THREAD) || is_lang(type, LI_GPU_SUBGROUP) ||
           is_lang(type, LI_GPU_GROUP) || is_lang(type, LI_GPU_RAY_QUERY) ||
           is_lang(type, LI_GPU_FIXED) || is_lang(type, LI_GPU_VERTEX) ||
           is_lang(type, LI_GPU_PIXEL);
}
static bool is_own_struct(Type type) {
    return type.kind == STRUCT_TYPE && !is_of_gpu(type);
}
// Whether the GPU gives a parameter of `type` to what `stage` starts, beside a `Fixed`.
static bool is_given(ShaderStage stage, Type type) {
    return stage == S_COMPUTE  ? is_lang(type, LI_GPU_THREAD) || is_lang(type, LI_GPU_SUBGROUP) ||
                                     is_lang(type, LI_GPU_GROUP)
           : stage == S_VERTEX ? is_lang(type, LI_GPU_VERTEX)
                               : is_lang(type, LI_GPU_PIXEL);
}
static bool gives_right(ShaderStage stage, Type type) {
    if (stage == S_COMPUTE) {
        return type.kind == UNIT;
    }
    if (stage == S_VERTEX) {
        return is_lang(type, LI_GPU_CORNER);
    }
    const Type given = is_lang(type, LI_OPTION) ? named_record(type)->generics.args[0].type : type;
    return given.kind == UNIT || is_own_struct(given);
}
static const char *returns(ShaderStage stage) {
    return stage == S_COMPUTE
               ? "nothing takes the result of what a dispatch starts: it writes what it finds to "
                 "the GPU's memory"
           : stage == S_VERTEX ? "what a draw starts for each corner gives a `Corner`"
                               : "what a draw starts for each pixel gives its color, a struct of "
                                 "its colors or an `Option` of either";
}
static const char *not_given(ShaderStage stage) {
    return stage == S_COMPUTE
               ? "nothing gives this parameter: after the root, what a dispatch starts takes a "
                 "`Thread`, a `Subgroup`, a `Group` or one `Fixed`"
           : stage == S_VERTEX
               ? "nothing gives this parameter: after the root, what a draw starts for each corner "
                 "takes a `Vertex` or one `Fixed`"
               : "nothing gives this parameter: after what the corners give, what a draw starts "
                 "for each pixel takes a `Pixel` or one `Fixed`";
}
void hold_started(Checker *c, Function *f, const Constant *marker, bool has_second) {
    const Span at = marker->item->at->span;
    const ShaderStage stage = stage_said(marker->type);
    if (!f || stage_of(f) != V_GPU) {
        tell_start(c, at,
                   COMBINE(c->arena, starter(stage), " starts a `gpu fn`, and this is none"));
        return;
    }
    if (f->unread_signature) {
        return;
    }
    f->started = stage;
    if (has_second) {
        return;
    }
    if (f->owner.name || f->trait) {
        tell_start(c, at,
                   COMBINE(c->arena, starter(stage),
                           " starts a function of a module, whose name is a value: this is one of "
                           "a type or of a trait"));
    }
    if (stage == S_COMPUTE) {
        const unsigned char *sides =
            (const unsigned char *)c->checked->constants.data + marker->offset;
        if (!read_bits(sides, 4) || !read_bits(sides + 4, 4) || !read_bits(sides + 8, 4)) {
            tell_start(c, at, "a group has a thread along each side, so no side is 0");
        }
    }
    const Span name = token_of(f->node, R_NAME)->span;
    if (f->result.kind != UNKNOWN && !gives_right(stage, f->result)) {
        const Node *ret = child_if_any(f->node, R_RET);
        tell_start(c, ret ? span_of(ret) : name, returns(stage));
    }
    const char *root = COMBINE(c->arena, "the first parameter of what ", starter(stage),
                               " starts is the root: a struct, by value");
    static const char from_corners[] =
        "the second parameter of what a draw starts for each pixel is what the corners give it: a "
        "struct by value, or `()`";
    const size_t arity = written_arity(f);
    const size_t stated = stage == S_FRAGMENT ? 2 : 1;
    if (arity < stated) {
        tell_start(c, name, arity ? from_corners : root);
    }
    bool has_fixed = false;
    for (size_t i = 0; i < arity; ++i) {
        const Type type = f->params[i].type;
        if (type.kind == UNKNOWN) {
            continue;
        }
        const char *why = NULL;
        if (i < stated) {
            if (!is_own_struct(type) && (!i || type.kind != UNIT)) {
                why = i ? from_corners : root;
            }
        } else if (is_lang(type, LI_GPU_FIXED)) {
            if (has_fixed) {
                why = "one `Fixed` holds all that is set as the pipeline is made, and this is the "
                      "second";
            }
            has_fixed = true;
        } else if (!is_given(stage, type)) {
            why = not_given(stage);
        }
        if (why) {
            tell_start(c, f->params[i].at->span, why);
        }
    }
}
