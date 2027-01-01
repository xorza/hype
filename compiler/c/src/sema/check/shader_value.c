#include "shader_value.h"
#include "call.h"
#include "inference.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/marker.h"
#include "sema/resolve/record.h"
#include "sema/resolve/requirements.h"
#include "sema/resolve/started.h"
#include "sema/resolve/variables.h"
#include "sema/types/callable.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "syntax/node.h"
#include <stdbool.h>
#include <stddef.h>

static Lang item_of(ShaderStage stage) {
    return stage == S_COMPUTE  ? LI_GPU_COMPUTE_SHADER
           : stage == S_VERTEX ? LI_GPU_VERTEX_SHADER
           : stage == S_MESH   ? LI_GPU_MESH_SHADER
           : stage == S_TASK   ? LI_GPU_TASK_SHADER
                               : LI_GPU_FRAGMENT_SHADER;
}
ShaderStage stage_of_shader(Type type) {
    return is_lang(type, LI_GPU_COMPUTE_SHADER)  ? S_COMPUTE
           : is_lang(type, LI_GPU_VERTEX_SHADER) ? S_VERTEX
           : is_lang(type, LI_GPU_MESH_SHADER)   ? S_MESH
           : is_lang(type, LI_GPU_TASK_SHADER)   ? S_TASK
                                                 : S_FRAGMENT;
}
static Type first_argument(Type type) {
    return named_record(type)->generics.args[0].type;
}
// What the type of the shader `f` is made of, by what is written: gives how many there are, or 0
// where one is not known, which is told of where `f` is declared.
static size_t shader_arguments(const Function *f, ShaderStage stage, Type of[4]) {
    const size_t arity = written_arity(f);
    size_t count = 0;
    if (arity < stated_params(stage)) {
        return 0;
    }
    of[count++] = f->params[0].type;
    if (stage == S_VERTEX) {
        if (!is_lang(f->result, LI_GPU_CORNER)) {
            return 0;
        }
        of[count++] = first_argument(f->result);
    } else if (stage == S_FRAGMENT) {
        of[count++] = f->params[1].type;
        of[count++] = is_lang(f->result, LI_OPTION) ? first_argument(f->result) : f->result;
    } else if (stage == S_MESH) {
        if (!is_lang(f->params[2].type, LI_GPU_MESH)) {
            return 0;
        }
        of[count++] = f->params[1].type;
        of[count++] = first_argument(f->params[2].type);
    } else if (stage == S_TASK) {
        if (!reference(f->params[1].type)) {
            return 0;
        }
        of[count++] = *element_of(f->params[1].type);
    }
    of[count] = unit_type();
    for (size_t i = arity; i-- > 1;) {
        if (is_lang(f->params[i].type, LI_GPU_FIXED)) {
            of[count] = first_argument(f->params[i].type);
        }
    }
    ++count;
    for (size_t i = 0; i < count; ++i) {
        if (of[i].kind == UNKNOWN) {
            return 0;
        }
    }
    return count;
}
Type shader_type(Checker *c, const Function *f, ShaderStage stage) {
    Record *shader = c->checked->lang.items[item_of(stage)]->value.record;
    const Generics g = fresh_arguments(c->arena, shader->generics);
    Type of[4];
    const size_t count = shader_arguments(f, stage, of);
    for (size_t i = 0; i < count; ++i) {
        g.args[i].type = of[i];
    }
    return record_instance(c->arena, shader, g);
}
Expr *shader_value(Checker *c, const Node *n, Function *f, ShaderStage stage) {
    Type of[4];
    if (held_to_none(f) || is_misread(f)) {
        return wrong_expr(c, n, NULL);
    }
    if (!shader_arguments(f, stage, of)) {
        hold_to_stage(c, f, n);
        return wrong_expr(c, n, NULL);
    }
    const Generics args = fresh_arguments(c->arena, f->generics);
    if (!read_arguments(c, n, f->name, args, 0, args.count)) {
        return wrong_expr(c, n, NULL);
    }
    const Item *item =
        require_lang(c->syntax, &c->checked->lang, item_of(stage), span_of(n),
                     stage == S_COMPUTE ? "the name of what a dispatch starts is a value of"
                                        : "the name of what a draw starts is a value of");
    if (!item || declared_type(c, item).kind == UNKNOWN) {
        return wrong_expr(c, n, NULL);
    }
    if (!infer_missing(c, n, args)) {
        abandon_arguments(args);
        return wrong_expr(c, n, NULL);
    }
    infer_stated(c, n, args, true);
    if (!open_arguments(args)) {
        (void)check_bounds(c, n, f, args);
    } else if (!known_bounds_hold(c, n, args, ALL_BOUNDS)) {
        abandon_arguments(args);
    }
    Function *own = function_instance(c->arena, f, args);
    Expr *shader = make_expr(c, n, SHADER, shader_type(c, own, stage), NULL);
    shader->value.callee = own;
    return shader;
}
