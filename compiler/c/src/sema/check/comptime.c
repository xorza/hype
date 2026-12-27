#include "comptime.h"
#include "inference.h"
#include "reflection.h"
#include "sema/machine/interpret.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/traits.h"
#include "sema/types/dynamic.h"
#include "sema/types/frame.h"
#include "sema/types/instance.h"
#include <assert.h>
#include <string.h>

// The trees of the values that wait on one another are checked on one stack: two may be as deep as
// a text nests.

const Item *constant_item(Checker *c, const Node *n) {
    if (n->kind != N_NAME && (n->kind != N_FIELD || required(n, R_BASE)->kind != N_NAME)) {
        return NULL;
    }
    const char *name = token_text(c->syntax, n->first);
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
                    .result = unknown_type(),
                    .qualified =
                        qualified_name(checked->program->arena, checked, item->module, item->name)};
    value->function = f;
    enqueue(checked, f);
}
void collect_defaults(Checked *checked, Record *record) {
    if (record->invalid_fields) {
        for (const Item *item = record->defaults; item; item = item->next) {
            Constant *value = item->value.constant;
            value->function->invalid = true;
            value->state = EVALUATED;
        }
        return;
    }
    for (size_t i = 0; i < record->count; i++) {
        const Member *field = &record->members[i];
        if (field->fallback) {
            collect_constant(checked, field->fallback->item);
            Function *f = field->fallback->function;
            f->generics = record->generics;
            f->owner = (Type){.kind = STRUCT_TYPE, .data.record = record, .name = record->name};
            f->result = field->type;
        }
    }
}
static void cycle(Syntax *syntax, const Item *item, const Node *at) {
    diagnose(syntax,
             (Problem){.span = span_of(at),
                       .text = combine(syntax->arena, "`", item->name, "` needs its own value"),
                       .note_file = &item->module->syntax->file,
                       .note_span = item->at->span,
                       .note = "declared here"});
}
typedef struct Callee Callee;
struct Callee {
    Function *function;
    Callee *next;
};
typedef struct Computing Computing;
struct Computing {
    Computing *outer;
    // The struct whose field needs the value, where one does, and where it is named.
    Record *layout;
    const Item *item;
    const Node *at;
    // The struct that the value's own body names, or that of a value it needs, where it is one
    // whose field, at `needed_at`, needs the value: told of where the body holds a value of it, and
    // else once nothing else is wrong with either.
    Record *needed;
    const Node *needed_at;
    // How many errors are of the declarations that its own body names.
    size_t errors_elsewhere;
    // The functions that its own body calls: with one that is wrong, nothing is computed.
    Callee *callees;
    // Whether its own body is being checked, whether that names `needed`, whether it needs a value
    // around it, which is computed already, whether one through which it needs itself is wrong, and
    // whether its own body names one that is wrong, which is told of there.
    bool own_body, named_here, needs_outer, in_doubt, names_wrong;
};
// Whether the field of `record` at `at`, which needs the value `v`, is reached by nothing but own
// bodies from that of `v`. What is wrong with those may be all there is to tell, so it is held.
static bool hold_cycle(const Checked *checked, Computing *v, Record *record, const Node *at) {
    for (const Computing *inner = checked->computing;; inner = inner->outer) {
        if (!inner->own_body) {
            return false;
        }
        if (inner == v) {
            break;
        }
    }
    for (Computing *inner = checked->computing; inner != v; inner = inner->outer) {
        inner->needs_outer = true;
    }
    if (!v->needed) {
        v->needed = record;
        v->needed_at = at;
    }
    v->named_here = v->named_here || v == checked->computing;
    // Its fields are not read yet, so nothing is said of them.
    record->invalid_fields = true;
    return true;
}
FieldCycle field_cycle(const Checked *checked, Record *record) {
    for (Computing *v = checked->computing; v; v = v->outer) {
        if (v->layout == record) {
            // It is of no wrong field so far, or it would not be read on.
            assert(v->needed || !record->invalid_fields);
            if (hold_cycle(checked, v, record, v->at)) {
                return CYCLE_HELD;
            }
            cycle(record->item->module->syntax, v->item, v->at);
            return CYCLE_TOLD;
        }
    }
    return NO_CYCLE;
}
ErrorsElsewhere errors_elsewhere(const Checked *checked) {
    const Computing *computing = checked->computing;
    if (!computing || !computing->own_body) {
        return (ErrorsElsewhere){0};
    }
    return (ErrorsElsewhere){.told = computing->item->module->syntax->error_count,
                             .elsewhere = computing->errors_elsewhere};
}
void add_errors_elsewhere(const Checked *checked, ErrorsElsewhere before) {
    Computing *computing = checked->computing;
    if (computing && computing->own_body) {
        // Those of one that is read within are among them.
        computing->errors_elsewhere =
            before.elsewhere + (computing->item->module->syntax->error_count - before.told);
    }
}
void note_callee(const Checked *checked, Arena *arena, Function *f) {
    Computing *computing = checked->computing;
    if (computing && computing->own_body) {
        Callee *callee = NEW(arena, Callee, 1);
        *callee = (Callee){.function = f, .next = computing->callees};
        computing->callees = callee;
    }
}
// Checks the body of `master`, which the value being computed calls: whether nothing is wrong with
// it.
static bool check_callee(Checker *c, Function *master) {
    c->checked->constant_levels += master->node->height;
    check_body(c->checked, master);
    c->checked->constant_levels -= master->node->height;
    return !master->invalid && !master->misfit;
}
typedef struct Pending Pending;
struct Pending {
    Function *function;
    Pending *next;
};
static bool prepare_function(Checker *c, Function *caller, Function *f, const Instruction *call,
                             Pending **tail) {
    if (!f) {
        return false;
    }
    Function *master = f->origin ? f->origin : f;
    if (master->checking || f->checking) {
        cycle(caller->module->syntax, c->function->constant->item, call->at->node);
        return false;
    }
    if (!check_callee(c, master)) {
        return false;
    }
    lower_body(c->checked, master, c->checked->program->arena);
    if (f->origin && !f->mir) {
        if (caller->depth >= 128 || oversized_list(argument_types(f->generics))) {
            return false;
        }
        f->depth = caller->depth + 1;
        f->caller = caller;
        f->called_at = call->at->node;
        (void)instantiate_body(c->checked, f);
        if (f->invalid) {
            return false;
        }
    }
    if (!f->mir && master->trait && master->intrinsic == NO_INTRINSIC) {
        return false;
    }
    if (f->mir && !f->mir->constant_ready && f->mir->preparing != c->function) {
        Pending *more = NEW(c->arena, Pending, 1);
        *more = (Pending){.function = f};
        (*tail)->next = more;
        *tail = more;
    }
    return true;
}
static bool prepare_reachable(Checker *c, Pending *first) {
    Pending *tail = first;
    for (Pending *p = first; p; p = p->next) {
        Function *caller = p->function;
        if (caller->invalid) {
            return false;
        }
        if (!caller->mir || caller->mir->constant_ready || caller->mir->preparing == c->function) {
            continue;
        }
        if (holds_room(caller->mir)) {
            const Token *name =
                caller->enclosing ? caller->node->first : token_of(caller->node, R_NAME);
            diagnose(
                caller->module->syntax,
                (Problem){
                    .span = name ? name->span : span_of(caller->node),
                    .text = "a comptime value is computed by this function, which holds an `async` "
                            "closure: the bytes of one are known once every function is checked"});
            return false;
        }
        caller->mir->preparing = c->function;
        finalize_mir(c->checked, caller, c->checked->program->arena);
        if (caller->invalid) {
            return false;
        }
        for (const BasicBlock *block = caller->mir->blocks; block; block = block->next) {
            Instruction *call = block->last;
            if (call->kind != INVOKE || indirect_call(call)) {
                continue;
            }
            call->data.call->method_slot = method_slot(call->data.call->callee);
            if (call->data.call->method_slot) {
                continue;
            }
            Function *f = resolve_method(c->arena, call->data.call->callee);
            call->data.call->callee = f;
            if (!prepare_function(c, caller, f, call, &tail)) {
                return false;
            }
        }
        for (const BasicBlock *block = caller->mir->blocks; block; block = block->next) {
            for (Instruction *i = block->first; i; i = i->next) {
                if (i->kind == QUERY_LAYOUT && incomplete_layout(i->args[0].type)) {
                    return false;
                }
                if (i->kind != ERASE_TYPE) {
                    continue;
                }
                const VTable *t = prepare_table(c->checked, caller, i);
                for (size_t k = first_method(c->checked); t && k < t->count; k++) {
                    if (!prepare_function(c, caller, t->methods[k], i, &tail)) {
                        return false;
                    }
                }
            }
        }
    }
    return true;
}

// A cycle is ready only if all the functions it can reach have been checked.
static bool prepare_calls(Checker *c) {
    Pending first = {.function = c->function};
    const bool ready = prepare_reachable(c, &first);
    for (Pending *p = &first; p; p = p->next) {
        Mir *mir = p->function->mir;
        if (mir && mir->preparing == c->function) {
            mir->constant_ready = ready;
            mir->preparing = NULL;
        }
    }
    return ready;
}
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
        append_visible(&out, (Text){text.data + first, last - first}, "\t");
        if (pos < text.length) {
            ++pos;
        }
    }
    repeat(&out, 0, 1);
    return out.data;
}
static void failed(Checker *c, Execution result) {
    const Item *item = c->function->constant->item;
    const char *name = c->picking ? "computing what this matches "
                       : item->node->kind == N_IF || item->node->kind == N_COMPTIME
                           ? "computing this condition "
                           : combine(c->arena, "computing `", item->name, "` ");
    Problem problem = {.span = item->at->span};
    const Instruction *i = result.at;
    switch (result.status) {
    case FINISHED:
        assert(false);
        return;
    case NO_EXTERNAL:
        if (i->kind == FUNCTION_REF) {
            diagnose(result.function->module->syntax,
                     (Problem){.span = span_of(i->at->node),
                               .text = "a comptime value reaches this `extern fn`: a function has "
                                       "an address only in the program"});
            return;
        }
        if (i->data.call->callee->intrinsic == SYSCALL) {
            problem.text =
                combine(c->arena, name, "asks the system, which runs only in the program", "");
        } else {
            const Function *function = i->data.call->callee;
            problem.note_file = &function->module->syntax->file;
            problem.note_span = token_of(function->node, R_NAME)->span;
            problem.note = "declared here";
            const bool variable = function->node->kind == N_EXTERN_LET;
            const char *reason =
                variable ? "`, a variable of a library, which is there only in the program"
                         : "`, an `extern fn`, which runs only in the program";
            problem.text = combine(c->arena, name, variable ? "reads `" : "calls `",
                                   combine(c->arena, function->name, reason, ""));
        }
        break;
    case PANICKED:
        problem.text =
            combine(c->arena, name, "panicked: ",
                    result.trap == FINISH_PANIC
                        ? one_line(c->arena, (Text){result.message.data, result.message.length})
                        : trap_message(result.trap));
        problem.note = "panicked here";
        break;
    case OUT_OF_STEPS:
        problem.text = combine(c->arena, name, "takes more than ",
                               combine(c->arena, numeral(c->arena, CONSTANT_STEPS), " steps", ""));
        break;
    case CALL_LIMIT:
        problem.text = combine(c->arena, name, "makes more than ",
                               combine(c->arena, numeral(c->arena, CONSTANT_CALLS),
                                       " calls inside one another, or more than ",
                                       combine(c->arena, numeral(c->arena, STACK_BYTES / MIB),
                                               " MiB of their locals", "")));
        problem.note = "called here";
        break;
    case INVALID_REFERENCE: {
        const Text before = {name, strlen(name) - 1};
        problem.text =
            combine(c->arena, copy_text(c->arena, before), ": ", undefined_message(result.why));
        problem.note = "here";
        break;
    }
    }
    if (problem.note && !problem.note_file) {
        problem.note_file = &result.function->module->syntax->file;
        problem.note_span = span_of(i && i->at ? i->at->node : result.function->body->node);
    }
    diagnose(c->syntax, problem);
}

bool standalone_constant(const Function *f) {
    return f->constant && !f->arity;
}
static bool heap_function(Checker *c, const Node *fn, const Node *stated) {
    const Node *shape = required(fn, R_SIGNATURE);
    const Node *param = child(shape, R_PARAMS);
    const Node *more = param ? param->next : NULL;
    if (!more) {
        more = child(shape, R_FROM);
    }
    if (!more) {
        more = child(shape, R_USES);
    }
    if (!more) {
        more = child(shape, R_MARKS);
    }
    if (!more) {
        more = stated;
    }
    if (!more && tag_of(shape, R_ASYNCNESS) == V_ASYNC) {
        more = shape;
    }
    if (!more && (!param || param->kind != N_PARAM)) {
        more = param ? param : shape;
    }
    Type heap = unknown_type();
    if (!more) {
        heap = read_type(c, required(param, R_TY));
        if (heap.kind != UNKNOWN && !is_lang(heap, LI_HEAP)) {
            more = param;
        }
    }
    if (more) {
        check_error(
            c, more,
            "the function of a `comptime` value is `fn(heap: Heap) -> T { }`, with nothing else");
        return false;
    }
    Function *f = c->function;
    f->params = bind_name(c, token_of(param, R_NAME), heap);
    f->params->slot = 1;
    f->params->mutable = tag_of(param, R_MUTABILITY) == V_MUTABLE;
    f->arity = 1;
    const Node *ret = child(shape, R_RET);
    f->result = ret ? read_type(c, ret) : unit_type();
    return true;
}
static void check_value(Checker *c) {
    Function *f = c->function;
    Constant *constant = f->constant;
    const Node *n = f->node->kind == N_COMPTIME ? required(f->node, R_INNER) : f->node;
    const size_t before = c->syntax->error_count;
    const Node *value = n;
    if (n->kind == N_FIELD_DECL) {
        value = required(n, R_DEFAULT);
    } else if (n->kind == N_IF || n->kind == N_WHEN) {
        value = required(n, R_CONDITION);
        f->result = primitive("bool");
    } else if (n->kind == N_MATCH) {
        c->picking = n;
        f->result = primitive("usize");
    } else {
        value = required(n, R_VALUE);
        const Node *type = child(n, R_TY);
        if (value->kind == N_COMPTIME_FN) {
            c->exposure = exposed_by(c->module, n, exposure_of_member(f));
            if (!heap_function(c, value, type)) {
                f->invalid = true;
                return;
            }
            c->exposure = V_PRIVATE;
            value = required(value, R_BODY);
        } else if (type) {
            c->exposure = exposed_by(c->module, n, exposure_of_member(f));
            f->result = read_type(c, type);
            c->exposure = V_PRIVATE;
        }
    }
    if (f->generics.count && !f->origin && reflects(c, value)) {
        f->reflecting = true;
        if (f->result.kind == UNKNOWN) {
            diagnose(c->syntax,
                     (Problem){.span = constant->item->at->span,
                               .text = "this asks what a parameter of its `impl` block is, so it "
                                       "states its type: `comptime NAME: usize = …`"});
            f->invalid = true;
        }
        return;
    }
    const Expect expect = (before != c->syntax->error_count && holds_error(f->result, 0)) ||
                                  (n->kind == N_FIELD_DECL && f->result.kind == UNKNOWN)
                              ? INVALID_HINT
                          : standalone_constant(f) ? GIVEN
                          : f->result.kind == UNIT ? DISCARD
                                                   : RETURNED;
    f->body = check_as(c, value, f->result, expect);
    settle_body(c);
    if (constant->setting) {
        const OptionSetting *setting = constant->setting;
        Checker from = *c;
        from.syntax = setting->syntax;
        const size_t errors = from.syntax->error_count;
        const Type declared = f->body->type;
        Expr *set = check_as(&from, required(setting->field, R_VALUE), declared, GIVEN);
        settle_body(&from);
        if (errors != from.syntax->error_count || set->kind != LITERAL) {
            f->invalid = true;
        } else {
            set->node = value;
            f->body = set;
        }
    }
    if (f->result.kind == UNKNOWN) {
        if (n->kind == N_FIELD_DECL) {
            f->invalid = true;
        } else {
            f->result = f->body->type;
        }
    }
    finish_body(c->checked, f);
    if (before != c->syntax->error_count || f->result.kind == UNKNOWN || f->invalid) {
        f->invalid = true;
        return;
    }
    constant->type = f->result;
}

static bool gives_one(Checker *c, const Expr *e, const Record *record) {
    // A field is read of what a reference lends too, whose value stands elsewhere.
    const Type type = e->kind == PROJECT ? without_reference(e->first->type) : e->type;
    if ((e->kind != DEREF && holds_by_value(c->arena, type, record)) ||
        ((e->kind == LET || e->kind == BOUND) && e->value.binding &&
         holds_by_value(c->arena, e->value.binding->type, record))) {
        return true;
    }
    for (const Expr *item = e->first; item; item = item->next) {
        if (gives_one(c, item, record)) {
            return true;
        }
    }
    return false;
}
// Whether the body holds a value of `record`, or of what holds one: its fields say how it ends.
static bool body_holds(Checker *c, const Record *record) {
    if (holds_by_value(c->arena, c->function->result, record) ||
        (c->function->body && gives_one(c, c->function->body, record))) {
        return true;
    }
    for (const Function *f = c->function->first_closure; f; f = f->next_closure) {
        for (size_t i = 0; i < f->arity; ++i) {
            if (holds_by_value(c->arena, f->params[i].type, record)) {
                return true;
            }
        }
        if (f->body && gives_one(c, f->body, record)) {
            return true;
        }
    }
    return false;
}

// Checks the body of the value being computed, and tells that it needs itself where that alone is
// wrong.
static void check_own_value(Checker *c) {
    Computing *computing = c->checked->computing;
    if (!computing || computing->item != c->function->constant->item) {
        check_value(c);
        return;
    }
    const Syntax *syntax = computing->item->module->syntax;
    const size_t before = syntax->error_count;
    computing->own_body = true;
    check_value(c);
    computing->own_body = false;
    bool wrong =
        computing->names_wrong || syntax->error_count - before > computing->errors_elsewhere;
    if (!computing->needed && computing->layout && body_holds(c, computing->layout)) {
        // The body does not name the struct: what it calls gives it one.
        computing->needed = computing->layout;
        computing->needed_at = computing->at;
    }
    if (computing->needed || computing->needs_outer) {
        for (const Callee *callee = computing->callees; callee; callee = callee->next) {
            wrong = !check_callee(c, callee->function) || wrong;
        }
    }
    if (computing->needed) {
        if (computing->needed == computing->layout) {
            computing->needed->invalid_fields = false;
        }
        if (body_holds(c, computing->needed) ||
            (!wrong && (computing->named_here || !computing->in_doubt))) {
            cycle(computing->needed->item->module->syntax, computing->item, computing->needed_at);
        }
        c->function->invalid = true;
    }
    if (computing->needs_outer) {
        computing->outer->in_doubt = computing->outer->in_doubt || wrong || computing->in_doubt;
        c->function->invalid = true;
    }
}

static void evaluate(Checker *c) {
    Function *f = c->function;
    Constant *constant = f->constant;
    if (f->origin && !f->origin->reflecting) {
        lower_body(c->checked, f->origin, c->checked->program->arena);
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
    const size_t first = c->syntax->problem_count;
    if (f->invalid || !prepare_calls(c)) {
        f->invalid = true;
        if (f->origin) {
            note_instance(f, first);
        }
        return;
    }
    const Execution result = evaluate_constant(c->checked, f);
    if (result.status != FINISHED) {
        failed(c, result);
        if (f->origin) {
            note_instance(f, first);
        }
        f->invalid = true;
        return;
    }
    constant->value = keep_result(c);
    if (!constant->value) {
        f->invalid = true;
        return;
    }
    constant->type = constant->value->type;
}

// Notes in the value being computed that its own body names `constant`, which has none.
static void note_wrong(const Checker *c, const Constant *constant) {
    Computing *computing = c->checked->computing;
    if (!constant->value && !constant->circular && !c->layout && computing && computing->own_body) {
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
        for (Computing *v = c->layout ? c->checked->computing : NULL; v; v = v->outer) {
            if (v->item == item && hold_cycle(c->checked, v, c->layout, at)) {
                return;
            }
        }
        cycle(c->syntax, item, at);
        return;
    }
    if (c->checked->constant_depth > CONSTANT_DEPTH) {
        check_error(c, at,
                    combine(c->arena, "more than ", numeral(c->arena, CONSTANT_DEPTH),
                            " comptime values wait on this one"));
        return;
    }
    const size_t height = item->node->height;
    if (c->checked->constant_levels + height > HEIGHT_MAX) {
        check_error(c, at,
                    combine(c->arena,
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
    Computing computing = {
        .outer = c->checked->computing, .layout = c->layout, .item = item, .at = at};
    c->checked->computing = &computing;
    evaluate(&inner);
    c->checked->computing = computing.outer;
    c->checked->constant_levels -= height;
    c->checked->constant_depth--;
    constant->state = EVALUATED;
    constant->circular = computing.needs_outer;
    note_wrong(c, constant);
}

Expr *computed(Checker *c, Constant *constant, const Node *at) {
    compute_item(c, constant->item, at);
    const Expr *value = constant->value;
    if (!value) {
        if (c->kept) {
            c->kept->wrong_value = true;
        }
        return make_expr(c, at, LITERAL, unknown_type(), NULL);
    }
    Expr *expr = make_expr(c, at, value->kind, value->type, NULL);
    expr->value = value->value;
    expr->named = constant;
    return expr;
}

static Item *constant_decl(Checker *c, const Node *n, const Token *id, const char *name) {
    Item *item = NEW(c->arena, Item, 1);
    Constant *value = NEW(c->arena, Constant, 1);
    *item = (Item){.name = name, .at = id, .node = n, .module = c->module, .value.constant = value};
    *value = (Constant){.item = item, .scope = c->bindings, .kind = CONSTANT_VALUE};
    return item;
}
Constant *constant_definition(Checker *c, const Node *n, const Token *id, const char *name) {
    return constant_decl(c, n, id, name)->value.constant;
}
void declare_defaults(Checker *c, Record *record) {
    if (record->state == COMPLETE) {
        collect_defaults(c->checked, record);
        return;
    }
    const Node *members = child(record->item->node, R_MEMBERS);
    for (const Node *d = members; d; d = d->next) {
        if (d->kind == N_COMPTIME) {
            return;
        }
    }
    Item **tail = &record->defaults;
    for (const Node *d = members; d; d = d->next) {
        if (d->kind != N_FIELD_DECL || !child(d, R_DEFAULT)) {
            continue;
        }
        const Node *id = required(d, R_NAME);
        if (id->kind != N_NAME) {
            continue;
        }
        const char *name = token_text(c->syntax, id->first);
        const Node *prior = members;
        for (; prior != d; prior = prior->next) {
            const Node *other = required(prior, R_NAME);
            if (other->kind == N_NAME && equals(spelling(c->syntax, other->first), name)) {
                break;
            }
        }
        if (prior != d) {
            continue;
        }
        const char *field = combine(c->arena, record->item->name, ".", name);
        *tail = constant_decl(c, d, id->first, field);
        collect_constant(c->checked, *tail);
        tail = &(*tail)->next;
    }
}
static Constant *local_value(Checker *c, const Node *n, const Token *id) {
    const char *name = token_text(c->syntax, id);
    const char *parent = c->function->name;
    const char *dot = c->function->owner.name || c->function->effect_owner || c->function->trait ||
                              c->function->implementation
                          ? strrchr(parent, '.')
                          : NULL;
    if (dot) {
        const char *owner = copy_text(c->arena, (Text){parent, (size_t)(dot - parent)});
        name = combine(c->arena, owner, ".", name);
    }
    Constant *value = constant_definition(c, n, id, name);
    value->enclosing = c->function;
    value->turn = c->turn;
    const Node *inner = n->kind == N_COMPTIME ? required(n, R_INNER) : n;
    compute_item(c, value->item, inner->kind == N_IF ? required(inner, R_CONDITION) : n);
    return value;
}

Expr *pick_value(Checker *c, const Node *n) {
    return local_value(c, n, n->first)->value;
}
Expr *local_constant(Checker *c, const Node *n) {
    const Token *id = token_of(n, R_NAME);
    const Node *expr = required(n, R_VALUE);
    const bool infer = !child(n, R_TY);
    Reflected info = infer ? read_reflected(c, expr) : (Reflected){0};
    if (info.kind == REFLECT_TYPE || info.kind == REFLECT_FIELD || info.kind == REFLECT_VARIANT ||
        info.kind == REFLECT_FIELDS || info.kind == REFLECT_VARIANTS ||
        info.kind == INVALID_REFLECTION ||
        (infer && info.kind == NOT_REFLECTED && starts_type(c, expr))) {
        if (info.kind == NOT_REFLECTED) {
            info.kind = INVALID_REFLECTION;
            check_error(c, expr,
                        "a name for a type is declared in a module, outside its functions and its "
                        "`impl` blocks");
        }
        const char *name = token_text(c->syntax, id);
        if (!check_name(c->syntax, id, name)) {
            return make_expr(c, n, LITERAL, unit_type(), NULL);
        }
        Turn *alias = NEW(c->arena, Turn, 1);
        *alias = (Turn){.name = name, .outer = c->turn, .bindings = c->bindings, .value = info};
        c->turn = alias;
    } else {
        Constant *value = local_value(c, n, id);
        bind_name(c, id, value->value ? value->type : unknown_type())->constant = value;
    }
    return make_expr(c, n, LITERAL, unit_type(), NULL);
}
static Expr *member_value(Checker *c, const Node *n, Function *f, Type owner) {
    const Token *id = token_of(n, R_NAME);
    const Token *at = token_of(f->node, R_NAME);
    check_visibility(c->module, id, f->module, f->node, at);
    check_available(c->module, id, f->module, f->node);
    const Node *base = required(n, R_BASE);
    const Item *type = record_if_any(owner) ? named_record(owner)->item : NULL;
    if (type && record_if_any(owner) == type->value.record &&
        (base->kind == N_BRACKET || (named_record(owner)->generics.count &&
                                     !equals(spelling(c->syntax, base->first), "Self")))) {
        owner = infer_instance(c, base, type->value.record);
        if (owner.kind == UNKNOWN) {
            return make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
    }
    Generics g = fresh_arguments(c->arena, f->generics);
    infer(g, f->owner, owner);
    if (!complete_arguments(c, base, g)) {
        if (f->constant->state == PENDING) {
            compute_item(c, f->constant->item, n);
        }
        const Type result =
            f->result.name && !depends_on_arguments(f->result) ? f->result : unknown_type();
        return make_expr(c, n, LITERAL, result, NULL);
    }
    if (!accepts_owner(c, id, f, owner, g)) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (g.count && !c->function) {
        diagnose(c->syntax, (Problem){.span = id->span,
                                      .text = "this is computed for the arguments of its `impl` "
                                              "block, so it is no argument of a type",
                                      .note_file = &f->module->syntax->file,
                                      .note_span = at->span,
                                      .note = "declared here"});
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    return constant_instance(c, n, f, g);
}
Expr *constant_instance(Checker *c, const Node *n, Function *f, Generics g) {
    if (!g.count) {
        return computed(c, f->constant, n);
    }
    if (f->constant->state == EVALUATING && f->result.kind == UNKNOWN) {
        cycle(c->syntax, f->constant->item, n);
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (f->constant->state == PENDING) {
        compute_item(c, f->constant->item, n);
    }
    if (f->invalid || f->result.kind == UNKNOWN) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (oversized_list(argument_types(g))) {
        check_error(c, n, combine(c->arena, "`", f->name, "` is asked here of a type " OVERSIZED));
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Function *instance = function_instance(c->arena, f, g);
    if (instance->constant == f->constant) {
        Item *item = NEW(c->arena, Item, 1);
        *item = *f->constant->item;
        instance->constant = NEW(c->arena, Constant, 1);
        *instance->constant =
            (Constant){.item = item, .function = instance, .kind = CONSTANT_VALUE};
        item->value.constant = instance->constant;
    }
    if (abstract_arguments(g)) {
        Expr *e = make_expr(c, n, GLOBAL, instance->result, NULL);
        e->named = instance->constant;
        return e;
    }
    instance->qualified = f->qualified;
    return computed(c, instance->constant, n);
}
typedef struct {
    Type owner;
    Function *member;
    enum { NO_OWNER, TYPE_OWNER, EFFECT_OWNER } kind;
} MemberConstant;
static MemberConstant member_constant(Checker *c, const Node *n) {
    const Node *base = required(n, R_BASE);
    const Node *head = base->kind == N_BRACKET ? required(base, R_BASE) : base;
    if (head->kind != N_NAME && head->kind != N_FIELD) {
        return (MemberConstant){0};
    }
    const char *name = token_text(c->syntax, head->first);
    if (local_binding(c, name)) {
        return (MemberConstant){0};
    }
    Type owner = primitive(name);
    if (head->kind == N_NAME && !strcmp(name, "Self") && c->function) {
        owner = c->function->owner;
    } else if (owner.kind == UNKNOWN) {
        const Item *item = item_named(c->module, name);
        if (head->kind == N_FIELD) {
            if (!item || !item->node || item->node->kind != N_FILE ||
                required(head, R_BASE)->kind != N_NAME) {
                return (MemberConstant){0};
            }
            item = item_named(item->module, token_text(c->syntax, head->last));
        }
        if (!item || !item->node) {
            return (MemberConstant){0};
        }
        if (item->node->kind == N_EFFECT) {
            const Token *id = token_of(n, R_NAME);
            Function *value = named_method(item->value.trait->functions, token_text(c->syntax, id));
            return (MemberConstant){.kind = EFFECT_OWNER, .member = value};
        }
        if (type_name(item)) {
            owner = named_type(c, item, base);
        } else if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
            const bool indirect = c->indirect;
            c->indirect = true;
            owner = declared_type(c, item);
            c->indirect = indirect;
        }
    }
    if ((!record_if_any(owner) || !named_record(owner)->item) && owner.kind != SIGNED &&
        owner.kind != UNSIGNED) {
        return (MemberConstant){0};
    }
    const Token *id = token_of(n, R_NAME);
    const char *member = token_text(c->syntax, id);
    return (MemberConstant){
        .kind = TYPE_OWNER, .owner = owner, .member = associated_item(c->checked, owner, member)};
}
const Item *qualified_constant(Checker *c, const Node *n) {
    const Item *item = constant_item(c, n);
    if (item) {
        return item;
    }
    const MemberConstant found = member_constant(c, n);
    return found.member && found.member->constant ? found.member->constant->item : NULL;
}
void no_member_constant(Checker *c, const Node *n, const char *owner) {
    const Token *id = token_of(n, R_NAME);
    const char *start = combine(c->arena, "`", owner, "` has no `comptime` value `");
    diagnose(c->syntax,
             (Problem){.span = id->span,
                       .text = combine(c->arena, start, token_text(c->syntax, id), "`")});
}
Expr *associated_value(Checker *c, const Node *n) {
    const MemberConstant found = member_constant(c, n);
    const Type owner = found.owner;
    if (found.member && found.member->constant) {
        return member_value(c, n, found.member, owner);
    }
    if (found.member && found.member->node->kind == N_COMPTIME_LET) {
        // A name for a type, which is told of where it is declared.
        const Node *declared = found.member->node;
        check_visibility(c->module, token_of(n, R_NAME), found.member->module, declared,
                         token_of(declared, R_NAME));
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (found.kind == NO_OWNER || (found.kind == TYPE_OWNER && owner.kind != STRUCT_TYPE)) {
        return NULL;
    }
    if (found.kind == EFFECT_OWNER) {
        check_error(c, required(n, R_BASE), "expected a value");
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    no_member_constant(c, n, named_record(owner)->item->name);
    return make_expr(c, n, LITERAL, unknown_type(), NULL);
}
