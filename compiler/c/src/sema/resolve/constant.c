#include "constant.h"
#include "base/arena.h"
#include "checker.h"
#include "circle.h"
#include "names.h"
#include "sema/drive/compute.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <string.h>

void collect_constant(Checked *checked, const Item *item) {
    Constant *value = item->value.constant;
    if (value->function) {
        return;
    }
    Function *f = NEW(checked->program->arena, Function, 1);
    *f = (Function){.module = item->module,
                    .package = item->module->scope->package,
                    .name = item->name,
                    .node = item->node,
                    .constant = value,
                    .result = unknown_type(),
                    .qualified =
                        qualified_name(checked->program->arena, checked, item->module, item->name)};
    value->function = f;
    enqueue(checked, f);
}

ErrorsElsewhere errors_elsewhere(const Checked *checked) {
    const Computing *computing = checked->computing;
    if (!computing || !computing->own_body) {
        return (ErrorsElsewhere){0};
    }
    return (ErrorsElsewhere){.told = computing->step.item->module->syntax->problems.error_count,
                             .elsewhere = computing->errors_elsewhere};
}

void add_errors_elsewhere(const Checked *checked, ErrorsElsewhere before) {
    Computing *computing = checked->computing;
    if (computing && computing->own_body) {
        // Those of one that is read within are among them.
        computing->errors_elsewhere =
            before.elsewhere +
            (computing->step.item->module->syntax->problems.error_count - before.told);
    }
}

Expr *computed(Checker *c, Constant *constant, const Node *at) {
    compute_item(c, constant->item, at);
    const Expr *value = constant->value;
    if (!value) {
        if (c->kept) {
            c->kept->wrong_value = true;
        }
        return wrong_expr(c, at, NULL);
    }
    Expr *expr = make_expr(c, at, value->kind, value->type, NULL);
    expr->value = value->value;
    expr->named = constant;
    return expr;
}

bool is_fallible(const Function *f) {
    return f->constant && f->arity && wraps(f->result, LI_RESULT);
}

Type constant_type(const Function *f) {
    return is_fallible(f) ? success_type(f->result) : f->result;
}

Item *constant_decl(Checker *c, const Node *n, const Token *id, const char *name) {
    Item *item = NEW(c->arena, Item, 1);
    Constant *value = NEW(c->arena, Constant, 1);
    *item = (Item){.name = name, .at = id, .node = n, .module = c->module, .value.constant = value};
    *value = (Constant){.item = item, .scope = c->bindings, .kind = CONSTANT_VALUE};
    return item;
}

Constant *constant_definition(Checker *c, const Node *n, const Token *id, const char *name) {
    return constant_decl(c, n, id, name)->value.constant;
}

Function *function_around(Function *f) {
    for (;;) {
        Function *outer = f->enclosing ? f->enclosing : f->constant ? f->constant->enclosing : NULL;
        if (!outer) {
            return f;
        }
        f = outer;
    }
}

// The constant of a body that `n` declares under the name `id`, computed: the one that a condition
// binds there where `id` is in it.
Constant *local_value(Checker *c, const Node *n, const Token *id) {
    const char *name = token_text(c->syntax, id);
    const char *parent = c->function->name;
    const char *dot = c->function->owner.name || c->function->effect_owner || c->function->trait ||
                              c->function->implementation
                          ? strrchr(parent, '.')
                          : NULL;
    if (dot) {
        const char *owner =
            copy_text(c->arena, (Text){.data = parent, .length = (size_t)(dot - parent)});
        name = COMBINE(c->arena, owner, ".", name);
    }
    Constant *value = constant_definition(c, n, id, name);
    value->enclosing = function_around(c->function);
    value->turn = c->turn;
    const Node *inner = n->kind == N_COMPTIME ? required(n, R_INNER) : n;
    if (inner->kind == N_IF && id != n->first) {
        value->finds = id;
    }
    compute_item(c, value->item, inner->kind == N_IF ? required(inner, R_CONDITION) : n);
    return value;
}

Constant *pick_value(Checker *c, const Node *n) {
    return local_value(c, n, n->first);
}

static void bind_after(Checker *c, const Node *n, const Binding *found, Binding *end) {
    if (found == end) {
        return;
    }
    bind_after(c, n, found->outer, end);
    // It sees what the condition does.
    Binding *names = c->bindings;
    c->bindings = end;
    Constant *value = local_value(c, n, found->at);
    c->bindings = names;
    (void)bind_constant(c, found->at, value);
}

void bind_what_is_found(Checker *c, const Node *n, const Constant *condition) {
    if (condition->found) {
        bind_after(c, n, condition->found, condition->scope);
    }
}
