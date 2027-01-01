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
#include "sema/resolve/record.h"
#include "sema/resolve/requirements.h"
#include "sema/resolve/variables.h"
#include "sema/types/callable.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/unify.h"
#include "syntax/node.h"
#include <stdbool.h>
#include <stddef.h>

Type shader_type(Checker *c, const Function *f) {
    Record *shader = c->checked->lang.items[LI_GPU_COMPUTE_SHADER]->value.record;
    const Generics g = fresh_arguments(c->arena, shader->generics);
    g.args[0].type = f->params[0].type;
    g.args[1].type = unit_type();
    for (size_t i = 1; i < written_arity(f); ++i) {
        if (is_lang(f->params[i].type, LI_GPU_FIXED)) {
            g.args[1].type = named_record(f->params[i].type)->generics.args[0].type;
        }
    }
    return record_instance(c->arena, shader, g);
}
Expr *shader_value(Checker *c, const Node *n, Function *f) {
    // That one has no root is told of where it is declared.
    if (held_to_none(f) || !written_arity(f) || f->params[0].type.kind == UNKNOWN) {
        return wrong_expr(c, n, NULL);
    }
    const Generics args = fresh_arguments(c->arena, f->generics);
    if (!read_arguments(c, n, f->name, args, 0, args.count)) {
        return wrong_expr(c, n, NULL);
    }
    const Item *item = require_lang(c->syntax, &c->checked->lang, LI_GPU_COMPUTE_SHADER, span_of(n),
                                    "the name of what a dispatch starts is a value of");
    if (!item || declared_type(c, item).kind == UNKNOWN) {
        return wrong_expr(c, n, NULL);
    }
    if (is_misread(f) || !infer_missing(c, n, args)) {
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
    Expr *shader = make_expr(c, n, SHADER, shader_type(c, own), NULL);
    shader->value.callee = own;
    return shader;
}
