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
           : is_lang(type, LI_GPU_MESH_STAGE)     ? S_MESH
           : is_lang(type, LI_GPU_TASK_STAGE)     ? S_TASK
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
           is_lang(type, LI_GPU_PIXEL) || is_lang(type, LI_GPU_MESH);
}
static bool is_own_struct(Type type) {
    return type.kind == STRUCT_TYPE && !is_of_gpu(type);
}
// Whether the GPU gives a parameter of `type` to what `stage` starts, beside a `Fixed`.
static bool is_given(ShaderStage stage, Type type) {
    switch (stage) {
    case S_VERTEX:
        return is_lang(type, LI_GPU_VERTEX);
    case S_FRAGMENT:
        return is_lang(type, LI_GPU_PIXEL);
    case S_COMPUTE:
        return is_lang(type, LI_GPU_THREAD) || is_lang(type, LI_GPU_SUBGROUP) ||
               is_lang(type, LI_GPU_GROUP);
    default:
        return is_lang(type, LI_GPU_THREAD) || is_lang(type, LI_GPU_GROUP);
    }
}
// Whether `type` is an `Array<u32, 3>`.
static bool is_sides(Type type) {
    if (array_length(type) != 3 || parameter_if_any(type)) {
        return false;
    }
    const Type side = *element_of(type);
    return side.kind == UNSIGNED && side.bits == 32 && !address_sized(side);
}
static bool gives_right(ShaderStage stage, Type type) {
    switch (stage) {
    case S_VERTEX:
        return is_lang(type, LI_GPU_CORNER);
    case S_FRAGMENT: {
        const Type given =
            is_lang(type, LI_OPTION) ? named_record(type)->generics.args[0].type : type;
        return given.kind == UNIT || is_own_struct(given);
    }
    case S_TASK:
        return is_sides(type);
    default:
        return type.kind == UNIT;
    }
}
static const char *returns(ShaderStage stage) {
    switch (stage) {
    case S_VERTEX:
        return "what a draw starts for each corner gives a `Corner`";
    case S_FRAGMENT:
        return "what a draw starts for each pixel gives its color, a struct of its colors or an "
               "`Option` of either";
    case S_MESH:
        return "nothing takes the result of what a draw starts for a mesh: its corners and "
               "triangles go to its `Mesh`";
    case S_TASK:
        return "a task gives how many groups of meshes it starts, an `Array<u32, 3>`";
    default:
        return "nothing takes the result of what a dispatch starts: it writes what it finds to "
               "the GPU's memory";
    }
}
static const char *not_given(ShaderStage stage) {
    switch (stage) {
    case S_VERTEX:
        return "nothing gives this parameter: after the root, what a draw starts for each corner "
               "takes a `Vertex` or one `Fixed`";
    case S_FRAGMENT:
        return "nothing gives this parameter: after what the corners give, what a draw starts "
               "for each pixel takes a `Pixel` or one `Fixed`";
    case S_MESH:
        return "nothing gives this parameter: after its `Mesh`, what a draw starts for a mesh "
               "takes a `Thread`, a `Group` or one `Fixed`";
    case S_TASK:
        return "nothing gives this parameter: after what it gives its meshes, a task takes a "
               "`Thread`, a `Group` or one `Fixed`";
    default:
        return "nothing gives this parameter: after the root, what a dispatch starts takes a "
               "`Thread`, a `Subgroup`, a `Group` or one `Fixed`";
    }
}
size_t stated_params(ShaderStage stage) {
    return stage == S_MESH ? 3 : stage == S_FRAGMENT || stage == S_TASK ? 2 : 1;
}
// What the parameter `nth` of what `stage` starts is, one of the first that it has.
static const char *stated_param(Arena *arena, ShaderStage stage, size_t nth) {
    if (!nth) {
        return COMBINE(arena, "the first parameter of what ", starter(stage),
                       " starts is the root: a struct, by value");
    }
    if (nth == 2) {
        return "the third parameter of what a draw starts for a mesh is its `Mesh`";
    }
    return stage == S_FRAGMENT ? "the second parameter of what a draw starts for each pixel is "
                                 "what the corners give it: a struct by value, or `()`"
           : stage == S_MESH   ? "the second parameter of what a draw starts for a mesh is what "
                                 "its task gives it: a struct by value, or `()`"
                               : "the second parameter of a task is what it gives its meshes: a "
                                 "`&mut` to a struct or to `()`";
}
// Whether `type` is that of the parameter `nth` of what `stage` starts, one of the first that it
// has.
static bool is_stated(ShaderStage stage, size_t nth, Type type) {
    if (nth == 2) {
        return is_lang(type, LI_GPU_MESH);
    }
    if (nth == 1 && stage == S_TASK) {
        if (type.kind != MUT_REF) {
            return false;
        }
        type = *element_of(type);
    }
    return is_own_struct(type) || (nth && type.kind == UNIT);
}
// What is wrong with the group of `sides` that a marker says for `stage`, or NULL. What each device
// has is by the [limits](https://docs.vulkan.org/spec/latest/chapters/limits.html) of Vulkan.
static const char *wrong_group(ShaderStage stage, const uint64_t sides[3]) {
    if (!sides[0] || !sides[1] || !sides[2]) {
        return "a group has a thread along each side, so no side is 0";
    }
    const bool is_compute = stage == S_COMPUTE;
    const uint64_t side_max = is_compute ? 256 : 128, z_max = is_compute ? 64 : 128;
    if (sides[0] <= side_max && sides[1] <= side_max && sides[2] <= z_max &&
        sides[0] * sides[1] * sides[2] <= side_max) {
        return NULL;
    }
    return is_compute ? "a group of a dispatch has up to 256 threads, and up to 64 along z: not "
                        "every GPU has more"
                      : "a group of a mesh or of a task has up to 128 threads: not every GPU has "
                        "more";
}
static bool is_mesh_count(uint64_t count) {
    return 1 <= count && count <= 256;
}
// Holds the numbers that `marker` says of `f`, which `stage` starts, to what each device has.
static void hold_numbers(Checker *c, Function *f, const Constant *marker, ShaderStage stage) {
    if (stage == S_VERTEX || stage == S_FRAGMENT) {
        return;
    }
    const unsigned char *said = (const unsigned char *)c->checked->constants.data + marker->offset;
    const uint64_t sides[3] = {read_bits(said, 4), read_bits(said + 4, 4), read_bits(said + 8, 4)};
    f->is_alone = sides[0] == 1 && sides[1] == 1 && sides[2] == 1;
    const Span at = marker->item->at->span;
    const char *why = wrong_group(stage, sides);
    if (why) {
        tell_start(c, at, why);
    }
    if (stage == S_MESH &&
        (!is_mesh_count(read_bits(said + 12, 4)) || !is_mesh_count(read_bits(said + 16, 4)))) {
        tell_start(c, at,
                   "a mesh has 1 to 256 corners and 1 to 256 triangles: not every GPU has more");
    }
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
    hold_numbers(c, f, marker, stage);
    const Span name = token_of(f->node, R_NAME)->span;
    if (f->result.kind != UNKNOWN && !gives_right(stage, f->result)) {
        const Node *ret = child_if_any(f->node, R_RET);
        tell_start(c, ret ? span_of(ret) : name, returns(stage));
    }
    const size_t arity = written_arity(f);
    const size_t stated = stated_params(stage);
    if (arity < stated) {
        tell_start(c, name, stated_param(c->arena, stage, arity));
    }
    bool has_fixed = false;
    for (size_t i = 0; i < arity; ++i) {
        const Type type = f->params[i].type;
        if (type.kind == UNKNOWN) {
            continue;
        }
        const char *why = NULL;
        if (i < stated) {
            if (!is_stated(stage, i, type)) {
                why = stated_param(c->arena, stage, i);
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
