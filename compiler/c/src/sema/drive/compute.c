#include "compute.h"
#include "base/arena.h"
#include "check.h"
#include "finalize.h"
#include "instantiate.h"
#include "reach.h"
#include "sema/check/comptime.h"
#include "sema/machine/interpret.h"
#include "sema/machine/kept.h"
#include "sema/machine/storage.h"
#include "sema/mir/lower.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/notes.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/circle.h"
#include "sema/resolve/constant.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

static const char *one_line(Arena *arena, Text text) {
    Buffer out = {.arena = arena};
    for (size_t pos = 0; pos < text.length;) {
        if (pos) {
            write_string(&out, ", ");
        }
        size_t first = pos, last = pos;
        while (pos < text.length && text.data[pos] != '\n') {
            if (!white_space(scalar(text.data, &pos))) {
                last = pos;
            } else if (first == last) {
                first = last = pos;
            }
        }
        // A zero byte would end the message, so it is by its number from here on.
        append_visible(&out, (Text){.data = text.data + first, .length = last - first}, "\t");
        if (pos < text.length) {
            ++pos;
        }
    }
    repeat(&out, 0, 1);
    return out.data;
}

// The `?` or the `fail` by which an error leaves at `n`.
static Span exit_span(const Node *n) {
    return n->kind == N_TRY ? n->last->span : n->first->span;
}
// Where a computation ended that gave no value.
static Note stopped(const Execution *result, const char *text) {
    const Instruction *i = result->at;
    const Function *f = result->function;
    return note_at(f->module->syntax, span_of(i && i->at ? i->at->node : f->body->node), text);
}
static void failed(Checker *c, Execution result) {
    const Item *item = c->function->constant->item;
    const char *name = COMBINE(c->arena, "computing ", computed_name(c->arena, item), " ");
    Problem problem = {.span = item->at->span};
    const Instruction *i = result.at;
    switch (result.status) {
    case FINISHED:
    // One that reaches a shader is told of before it runs.
    case NO_SHADER:
        assert(false);
        return;
    case NO_EXTERNAL:
        if (i->data.call.callee->intrinsic == SYSCALL) {
            problem.text =
                COMBINE(c->arena, name, "asks the system, which runs only in the program");
        } else {
            const Function *function = i->data.call.callee;
            problem = with_note(c->arena, problem,
                                note_at(function->module->syntax,
                                        token_of(function->node, R_NAME)->span, "declared here"));
            const bool variable = function->node->kind == N_EXTERN_LET;
            const char *reason =
                variable ? "`, a variable of a library, which is there only in the program"
                         : "`, an `extern fn`, which runs only in the program";
            problem.text =
                COMBINE(c->arena, name, variable ? "reads `" : "calls `", function->name, reason);
        }
        break;
    case PANICKED:
        if (result.is_told) {
            problem.text = COMBINE(c->arena, name, "failed: ",
                                   one_line(c->arena, (Text){.data = result.message.data,
                                                             .length = result.message.length}));
            const Function *left = result.function;
            problem = with_note(
                c->arena, problem,
                note_at(left->module->syntax, exit_span(result.at->at->node), "failed here"));
            break;
        }
        problem.text = COMBINE(c->arena, name, "panicked: ",
                               result.trap == FINISH_PANIC
                                   ? one_line(c->arena, (Text){.data = result.message.data,
                                                               .length = result.message.length})
                                   : trap_message(result.trap));
        problem = with_note(c->arena, problem, stopped(&result, "panicked here"));
        break;
    case OUT_OF_STEPS:
        problem.text = COMBINE(c->arena, name, "takes more than ",
                               numeral(c->arena, CONSTANT_STEPS), " steps");
        break;
    case CALL_LIMIT:
        problem.text =
            COMBINE(c->arena, name, "makes more than ", numeral(c->arena, CONSTANT_CALLS),
                    " calls inside one another, or more than ",
                    numeral(c->arena, STACK_BYTES / MIB), " MiB of their locals");
        problem = with_note(c->arena, problem, stopped(&result, "called here"));
        break;
    case INVALID_REFERENCE: {
        const Text before = {.data = name, .length = strlen(name) - 1};
        problem.text =
            COMBINE(c->arena, copy_text(c->arena, before), ": ", undefined_message(result.why));
        problem = with_note(c->arena, problem, stopped(&result, "here"));
        break;
    }
    }
    diagnose(c->syntax, problem);
}

bool check_callee(Checked *checked, Function *master) {
    checked->constant_levels += master->node->height;
    check_body(checked, master);
    checked->constant_levels -= master->node->height;
    return !master->invalid && !master->misfit;
}

// Checks the body of the value being computed, and tells that it needs itself where that alone is
// wrong.
static void check_own_value(Checker *c) {
    Computing *computing = c->checked->computing;
    if (!computing || computing->step.item != c->function->constant->item) {
        check_value(c);
        return;
    }
    const Syntax *syntax = computing->step.item->module->syntax;
    const size_t before = syntax->problems.error_count;
    computing->own_body = true;
    check_value(c);
    computing->own_body = false;
    bool is_wrong = computing->names_wrong ||
                    syntax->problems.error_count - before > computing->errors_elsewhere;
    if (!computing->needed && computing->layout && body_holds(c, computing->layout)) {
        // The body does not name the struct: what it calls gives it one.
        computing->needed = computing->layout;
        note_circle(c->checked, computing->step);
    }
    if (computing->needed || computing->needs_outer) {
        for (const Callee *callee = computing->callees; callee; callee = callee->next) {
            is_wrong = !check_callee(c->checked, callee->function) || is_wrong;
        }
    }
    if (computing->needed) {
        bool named_here = false;
        for (const Circle *circle = computing->circles; circle; circle = circle->next) {
            named_here = named_here || circle->direct;
        }
        if (body_holds(c, computing->needed) ||
            (!is_wrong && (named_here || !computing->in_doubt))) {
            for (const Circle *circle = computing->circles; circle; circle = circle->next) {
                // Beside one that needs itself it is not known what else the body needs.
                if (!circle->direct || !computing->names_circular) {
                    note_circle(c->checked, circle->first);
                }
            }
        }
        c->function->invalid = true;
    }
    if (computing->needs_outer) {
        computing->outer->in_doubt = computing->outer->in_doubt || is_wrong || computing->in_doubt;
        c->function->invalid = true;
    }
}

// `f` gives no value, which the problems from `first` on tell.
static void computed_nothing(Function *f, size_t first) {
    f->invalid = true;
    if (f->origin) {
        note_instance(f, first);
    }
}

static void evaluate(Checker *c) {
    Function *f = c->function;
    Constant *constant = f->constant;
    if (c->checked->lang.wrong || (f->origin && !prepare_arguments(c, f->generics))) {
        f->invalid = true;
        return;
    }
    if (f->origin && !f->origin->reflecting) {
        lower_body(c->checked, f->origin, c->checked->program->arena);
        check_mir(c->checked, f->origin);
        if (!f->origin->mir || f->origin->invalid) {
            f->invalid = true;
            return;
        }
        (void)instantiate_body(c->checked, f);
    } else {
        check_own_value(c);
        if ((!f->origin && f->generics.count) || f->invalid) {
            return;
        }
        lower_body(c->checked, f, c->checked->program->arena);
    }
    const size_t first = c->syntax->problems.count;
    if (f->invalid || !reach_value(c)) {
        computed_nothing(f, first);
        return;
    }
    const Execution result = evaluate_mir(c->checked, f, NULL);
    if (result.status != FINISHED) {
        failed(c, result);
        computed_nothing(f, first);
        return;
    }
    constant->value = keep_result(c->checked, f);
    if (!constant->value) {
        computed_nothing(f, first);
        return;
    }
    constant->type = constant->value->type;
}

// Notes in the value being computed that its own body names `constant`, which has none.
static void note_wrong(const Checker *c, const Constant *constant) {
    Computing *computing = c->checked->computing;
    if (constant->value || c->layout || c->kept || !computing || !computing->own_body) {
        return;
    }
    if (constant->circular) {
        computing->names_circular = true;
    } else {
        computing->names_wrong = true;
    }
}

void compute_item(Checker *c, const Item *item, const Node *at) {
    Constant *constant = item->value.constant;
    if (constant->state == EVALUATED) {
        note_wrong(c, constant);
        return;
    }
    if (constant->state == EVALUATING) {
        value_cycle(c, item, at);
        return;
    }
    assert(has_read(c->checked, NAMES_READ));
    if (c->checked->constant_depth > CONSTANT_DEPTH) {
        check_error(c, at,
                    COMBINE(c->arena, "more than ", numeral(c->arena, CONSTANT_DEPTH),
                            " comptime values wait on this one"));
        return;
    }
    const size_t height = item->node->height;
    if (c->checked->constant_levels + height > HEIGHT_MAX) {
        check_error(c, at,
                    COMBINE(c->arena,
                            "this comptime value and those that wait on it nest deeper than ",
                            numeral(c->arena, HEIGHT_MAX), " levels together"));
        return;
    }
    collect_constant(c->checked, item);
    Checker inner = {.checked = c->checked,
                     .arena = c->arena,
                     .function = constant->function,
                     .generics = constant->function->generics,
                     .module = item->module,
                     .syntax = item->module->syntax,
                     .bindings = constant->scope};
    inner.turn = constant->turn;
    if (constant->enclosing) {
        inner.generics = constant->enclosing->generics;
        inner.function->owner = constant->enclosing->owner;
    }
    constant->state = EVALUATING;
    c->checked->constant_depth++;
    c->checked->constant_levels += height;
    const ErrorsElsewhere before = errors_elsewhere(c->checked);
    Computing computing = {.outer = c->checked->computing,
                           .layout = c->layout,
                           .step = {.module = c->module, .item = item, .at = at}};
    c->checked->computing = &computing;
    const size_t first = inner.syntax->problems.count;
    evaluate(&inner);
    if (!constant->enclosing) {
        note_declaration(inner.function, first);
    }
    c->checked->computing = computing.outer;
    add_errors_elsewhere(c->checked, before);
    c->checked->constant_levels -= height;
    c->checked->constant_depth--;
    constant->state = EVALUATED;
    constant->circular = computing.needs_outer;
    note_wrong(c, constant);
}
