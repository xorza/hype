#include "comptime.h"
#include "instance.h"
#include "interpret.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

static const Type unknown = {.name = "?"};

const Item *constant_item(Checker *c, const Node *n) {
    if (n->kind != N_NAME && (n->kind != N_FIELD || required(n, R_BASE)->kind != N_NAME)) {
        return NULL;
    }
    const char *name = copy_text(c->arena, spelling(c->syntax, n->first));
    const Item *item = item_named(c->module, name);
    if (n->kind == N_FIELD) {
        if (!item || !item->node || item->node->kind != N_FILE) {
            return NULL;
        }
        item = lookup_item(c->module, n);
    }
    return item && item->node && item->node->kind == N_COMPTIME_LET && !type_name(item) ? item
                                                                                        : NULL;
}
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
                    .result = unknown,
                    .qualified =
                        qualified_name(checked->program->arena, checked, item->module, item->name)};
    value->function = f;
    enqueue(checked, f);
}
static void cycle(Syntax *syntax, const Item *item, const Node *at) {
    diagnose(syntax,
             (Problem){.span = span_of(at),
                       .text = combine(syntax->arena, "`", item->name, "` needs its own value"),
                       .note_file = &item->module->syntax.file,
                       .note_span = item->at->span,
                       .note = "declared here"});
}
typedef struct Pending Pending;
struct Pending {
    Function *function;
    Pending *next;
};
static bool prepare_calls(Checker *c) {
    Function *entry = c->function;
    Pending first = {.function = entry};
    Pending *tail = &first;
    for (Pending *p = &first; p; p = p->next) {
        Function *caller = p->function;
        if (caller->invalid) {
            return false;
        }
        if (!caller->mir || caller->mir->offsets) {
            continue;
        }
        for (const BasicBlock *block = caller->mir->blocks; block; block = block->next) {
            Instruction *call = block->last;
            if (call->kind != INVOKE) {
                continue;
            }
            if (call->callee->trait && lower_operator(c->checked, caller->mir, call)) {
                continue;
            }
            Function *f = resolve_method(c->arena, call->callee);
            call->callee = f;
            Function *master = f->origin ? f->origin : f;
            if (master->checking) {
                cycle(&caller->module->syntax, entry->constant->item, call->at->node);
                return false;
            }
            check_body(c->checked, master);
            if (master->invalid) {
                return false;
            }
            lower_body(c->checked, master);
            if (f->origin && !f->mir) {
                if (caller->depth >= 128 || argument_types(f->generics) > TYPE_LIMIT) {
                    return false;
                }
                f->depth = caller->depth + 1;
                f->caller = caller;
                f->called_at = call->at->node;
                instantiate_body(c->checked, f);
            }
            if (f->mir && !f->mir->offsets) {
                tail->next = NEW(c->arena, Pending, 1);
                tail = tail->next;
                *tail = (Pending){.function = f};
            }
        }
        check_flow(caller, c->arena);
        if (caller->invalid) {
            return false;
        }
    }
    return true;
}

static void failed(Checker *c, Execution result) {
    const Item *item = c->function->constant->item;
    const char *name = combine(c->arena, "computing `", item->name, "` ");
    Problem problem = {.span = item->at->span};
    const Instruction *i = result.at;
    switch (result.status) {
    case FINISHED:
        assert(false);
        return;
    case NO_EXTERNAL:
        if (i->callee->intrinsic == SYSCALL) {
            problem.text =
                combine(c->arena, name, "asks the system, which runs only in the program", "");
        } else {
            const Function *function = i->callee;
            problem.note_file = &function->module->syntax.file;
            problem.note_span = token_of(function->node, R_NAME)->span;
            problem.note = "declared here";
            problem.text =
                combine(c->arena, name, "calls `",
                        combine(c->arena, function->name,
                                "`, an `extern fn`, which runs only in the program", ""));
        }
        break;
    case PANICKED:
        problem.text = combine(c->arena, name, "panicked: ", trap_message(result.trap));
        problem.note = "panicked here";
        break;
    case OUT_OF_STEPS:
        problem.text = combine(c->arena, name, "takes more than 100000000 steps", "");
        break;
    case CALL_LIMIT:
        problem.text = combine(
            c->arena, name,
            "makes more than 10000 calls inside one another, or more than 8 MiB of their locals",
            "");
        problem.note = "called here";
        break;
    case INVALID_REFERENCE:
        problem.text = combine(c->arena, name, "uses an invalid reference", "");
        problem.note = "here";
        break;
    }
    if (problem.note && !problem.note_file) {
        problem.note_file = &result.function->module->syntax.file;
        problem.note_span = span_of(i && i->at ? i->at->node : result.function->body->node);
    }
    diagnose(c->syntax, problem);
}

static void evaluate(Checker *c) {
    Function *f = c->function;
    Constant *constant = f->constant;
    const Node *value = required(f->node, R_VALUE);
    const size_t before = c->syntax->problem_count;
    const Node *type = child(f->node, R_TY);
    if (type) {
        f->result = read_type(c, type);
    }
    f->body = check_as(c, value, f->result, GIVEN);
    if (!type) {
        f->result = f->body->type;
    }
    finish_body(c->checked, f);
    if (before != c->syntax->problem_count || f->result.kind == UNKNOWN || f->invalid) {
        f->invalid = true;
        return;
    }
    lower_body(c->checked, f);
    if (!prepare_calls(c)) {
        f->invalid = true;
        return;
    }
    const Execution result = evaluate_constant(c->checked, f);
    if (result.status != FINISHED) {
        failed(c, result);
        f->invalid = true;
        return;
    }
    constant->value = keep_result(c, result.bytes);
    if (!constant->value) {
        f->invalid = true;
        return;
    }
    constant->type = constant->value->type;
}

void compute_item(Checker *c, const Item *item, const Node *at) {
    Constant *constant = item->value.constant;
    if (constant->state == EVALUATED) {
        return;
    }
    if (constant->state == EVALUATING) {
        cycle(c->syntax, item, at);
        return;
    }
    if (c->checked->constant_depth >= 128) {
        check_error(c, at, "more than 128 comptime values wait on this one");
        return;
    }
    collect_constant(c->checked, item);
    Checker inner = {.checked = c->checked,
                     .arena = c->arena,
                     .function = constant->function,
                     .module = item->module,
                     .syntax = &item->module->syntax,
                     .bindings = constant->scope};
    constant->state = EVALUATING;
    c->checked->constant_depth++;
    evaluate(&inner);
    c->checked->constant_depth--;
    constant->state = EVALUATED;
}

Expr *computed(Checker *c, Constant *constant, const Node *at) {
    compute_item(c, constant->item, at);
    const Expr *value = constant->value;
    if (!value) {
        return make_expr(c, at, LITERAL, unknown, NULL);
    }
    Expr *expr = make_expr(c, at, value->kind, value->type, NULL);
    expr->value = value->value;
    expr->named = constant;
    return expr;
}

Expr *local_constant(Checker *c, const Node *n) {
    const Token *id = token_of(n, R_NAME);
    if (!child(n, R_TY) && starts_type(c, required(n, R_VALUE))) {
        diagnose(c->syntax, (Problem){.span = id->span,
                                      .text = "a name for a type is declared in a module, outside "
                                              "its functions and its `impl` blocks"});
    } else {
        Item *item = NEW(c->arena, Item, 1);
        Constant *value = NEW(c->arena, Constant, 1);
        *item = (Item){.name = copy_text(c->arena, spelling(c->syntax, id)),
                       .at = id,
                       .node = n,
                       .module = c->module,
                       .value.constant = value};
        *value = (Constant){.item = item, .scope = c->bindings, .kind = CONSTANT_VALUE};
        compute_item(c, item, n);
        bind_name(c, id, value->value ? value->type : unknown)->constant = value;
    }
    return make_expr(c, n, LITERAL, (Type){.kind = UNIT, .name = "()"}, NULL);
}
