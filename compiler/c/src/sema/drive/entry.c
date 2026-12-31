#include "entry.h"
#include "base/arena.h"
#include "check.h"
#include "instantiate.h"
#include "manifest/manifest.h"
#include "sema/check/methods.h"
#include "sema/hir/hir.h"
#include "sema/mir/lower.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/entry.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/on_demand.h"
#include "sema/resolve/when.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <string.h>

static Operand temporary(Builder *b, Type type) {
    return (Operand){.type = type, .slot = add_local(b->storage, b->mir, type, NULL)};
}
static Function *begin(Builder *b, Checked *checked, const Function *entry, const char *name,
                       Type result) {
    Arena *arena = checked->program->arena;
    Function *start = NEW(arena, Function, 1);
    *start = (Function){.module = entry->module,
                        .package = entry->package,
                        .node = entry->node,
                        .name = name,
                        .qualified = qualified_name(arena, checked, entry->module, name),
                        .result = result,
                        .mir = NEW(arena, Mir, 1)};
    *start->mir = (Mir){0};
    enqueue(checked, start);
    *b = (Builder){.storage = arena, .function = start, .mir = start->mir, .checked = checked};
    (void)temporary(b, start->result);
    place(b, fresh(b));
    return start;
}
static Expr *source(Builder *b, ExprKind kind, Type type) {
    return new_expr(b->storage, b->function->node, kind, type, NULL);
}
static void invoke(Builder *b, Function *f, Operand *args, size_t dest, BasicBlock *next) {
    Expr *at = source(b, CALL, f->result);
    at->value.callee = f;
    emit(b, (Instruction){.kind = INVOKE,
                          .dest = dest,
                          .args = args,
                          .at = at,
                          .target = next,
                          .data.call = &(Invocation){.callee = f, .arity = f->arity}});
}
static void status(Builder *b, Operand dest, uint64_t value) {
    emit(b, (Instruction){.kind = COPY,
                          .dest = dest.slot,
                          .field = dest.field,
                          .args =
                              (Operand[1]){{.type = dest.type, .slot = SIZE_MAX, .value = value}}});
}
static void success(Builder *b, Operand dest, Operand value) {
    if (value.type.kind == UNIT) {
        status(b, dest, 0);
    } else {
        value.moving = true;
        emit(b, (Instruction){.kind = COPY,
                              .dest = dest.slot,
                              .field = dest.field,
                              .args = (Operand[1]){value}});
    }
    emit(b, (Instruction){.kind = RET});
}
static void lend(Builder *b, Operand value, Operand dest) {
    emit(b, (Instruction){.kind = ADDRESS,
                          .dest = dest.slot,
                          .args = (Operand[1]){value},
                          .at = source(b, BORROW, dest.type)});
}
static void fallible(Builder *b, Operand dest, Operand result, Function *failed) {
    const Record *r = record_of(result.type);
    Operand tag = temporary(b, tag_type(r));
    emit(b, (Instruction){.kind = DISCRIMINANT, .args = (Operand[1]){result}, .dest = tag.slot});
    BasicBlock *ok = fresh(b);
    BasicBlock *err = fresh(b);
    emit(b, (Instruction){.kind = SWITCH,
                          .args = (Operand[1]){tag},
                          .target = ok,
                          .data.branch = &(Branch){.other = err}});
    place(b, ok);
    success(b, dest, project(b->storage, result, &r->members[0]));
    place(b, err);
    Operand error = project(b->storage, result, &r->members[1]);
    error.moving = false;
    Operand ref = temporary(b, reference_to(b->storage, SHARED_REF, error.type));
    lend(b, error, ref);
    Operand *shown = NEW(b->storage, Operand, 1);
    *shown = temporary(b, failed->params[0].type);
    emit(b, (Instruction){.kind = ERASE_TYPE,
                          .args = (Operand[1]){ref},
                          .dest = shown->slot,
                          .at = source(b, ERASE, shown->type)});
    Operand unit = temporary(b, failed->result);
    BasicBlock *drop = fresh(b);
    invoke(b, failed, shown, unit.slot, drop);
    place(b, drop);
    BasicBlock *done = fresh(b);
    emit(b, (Instruction){.kind = DESTROY,
                          .args = (Operand[1]){{.type = error.type}},
                          .dest = error.slot,
                          .field = error.field,
                          .target = done});
    place(b, done);
    status(b, dest, 1);
    emit(b, (Instruction){.kind = RET});
}
static Function *instance(Checked *checked, Function *entry, Generics g) {
    Function *called = function_instance(checked->program->arena, entry, g);
    if (called->index == SIZE_MAX) {
        enqueue_instance(checked, called);
        lower_body(checked, entry, checked->program->arena);
        (void)instantiate_body(checked, called);
        check_bodies(checked, called->next);
    }
    return called;
}

static Operand text_arg(Builder *b, const char *text, Type type) {
    Expr *literal = source(b, LITERAL, type);
    literal->value.text = (Text){.data = text, .length = strlen(text)};
    return operand(b, literal);
}

static Operand *one_arg(Builder *b, Operand value) {
    Operand *arg = NEW(b->storage, Operand, 1);
    *arg = value;
    return arg;
}

static Operand moved_temporary(Builder *b, Type type) {
    Operand value = temporary(b, type);
    value.moving = true;
    return value;
}

static void branch(Builder *b, Operand arg, uint64_t value, BasicBlock *yes, BasicBlock *no) {
    emit(b, (Instruction){.kind = SWITCH,
                          .args = &arg,
                          .target = yes,
                          .data.branch = &(Branch){.value = value, .other = no}});
}

static Function *start_cases(Checked *checked, Function *entry, Function *once) {
    const Test *run = &entry->start->test;
    const char *name = combine(checked->program->arena, entry->name, ".cases", "");
    Builder b = {0};
    Function *all = begin(&b, checked, entry, name, primitive("u8"));
    Function *make = lang_function(checked, LI_TEST_CASES);
    Function *more = lang_function(checked, LI_NEXT_CASE);
    const Operand held = temporary(&b, make->result);
    Operand changed = moved_temporary(&b, more->params[0].type);
    const Operand lent = temporary(&b, once->params[0].type);
    const Operand again = temporary(&b, more->result);
    Operand *args = NEW(b.storage, Operand, 3);
    args[0] = moved_temporary(&b, make->params[0].type);
    args[1] = text_arg(&b, run->name, make->params[1].type);
    args[2] = (Operand){
        .type = make->params[2].type, .slot = SIZE_MAX, .value = run->count ? run->count : 1};
    BasicBlock *next = fresh(&b);
    BasicBlock *check = fresh(&b);
    BasicBlock *call = fresh(&b);
    BasicBlock *after = fresh(&b);
    BasicBlock *passed = fresh(&b);
    BasicBlock *end = fresh(&b);
    BasicBlock *done = fresh(&b);
    invoke(&b, make, args, held.slot, next);
    place(&b, next);
    lend(&b, held, changed);
    invoke(&b, more, one_arg(&b, changed), again.slot, check);
    place(&b, check);
    branch(&b, again, 1, call, passed);
    place(&b, call);
    lend(&b, held, lent);
    invoke(&b, once, one_arg(&b, lent), 0, after);
    place(&b, after);
    branch(&b, (Operand){.type = all->result}, 0, next, end);
    place(&b, passed);
    status(&b, (Operand){.type = all->result}, 0);
    jump(&b, end);
    place(&b, end);
    emit(&b, (Instruction){.kind = DESTROY,
                           .args = (Operand[1]){{.type = held.type}},
                           .dest = held.slot,
                           .target = done});
    place(&b, done);
    emit(&b, (Instruction){.kind = RET});
    finish_body(checked, all);
    return all;
}

static void start_call(Builder *b, Function *called, Operand cases, Operand value) {
    Operand *args = NEW(b->storage, Operand, called->arity);
    for (size_t j = 0; j < called->arity; j++) {
        const Binding *param = &called->params[j];
        const Type type = param->type;
        args[j] = moved_temporary(b, type);
        if (param->effect) {
            if (cases.slot != SIZE_MAX && same_type(type, cases.type)) {
                args[j] = cases;
            } else {
                lend(b, temporary(b, *element_of(type)), args[j]);
            }
        } else if (!is_lang(type, LI_HEAP)) {
            Function *make = NULL;
            Operand *given = NULL;
            if (cases.slot != SIZE_MAX) {
                Function *maker = lang_function(b->checked, LI_MADE_VALUE);
                Generics types = fresh_arguments(b->storage, maker->generics);
                types.args[0].type = type;
                make = instance(b->checked, maker, types);
                given = NEW(b->storage, Operand, 3);
                given[1] = text_arg(b, param->name, make->params[1].type);
                given[2] = cases;
            } else {
                make = lang_function(b->checked, LI_BENCH_OF);
                given = NEW(b->storage, Operand, 1);
            }
            given[0] = moved_temporary(b, make->params[0].type);
            BasicBlock *made = fresh(b);
            invoke(b, make, given, args[j].slot, made);
            place(b, made);
        }
    }
    BasicBlock *returned = fresh(b);
    invoke(b, called, args, value.slot, returned);
    place(b, returned);
}

static Operand start_job(Builder *b, Function *entry, Operand *cases) {
    Arena *arena = b->storage;
    Checked *checked = b->checked;
    Function *runtime = lang_function(checked, LI_RUNTIME_RUN);
    const Type status_type = primitive("u8");
    const Type lent_status = reference_to(arena, MUT_REF, status_type);
    Builder body = {0};
    Function *closure =
        begin(&body, checked, entry, combine(arena, entry->name, ".{start}", ""), unit_type());
    closure->enclosing = entry;
    closure->waits = true;
    closure->callable = *element_of(runtime->params[0].type);
    const size_t count = cases->slot != SIZE_MAX ? 2U : 1U;
    Item *item = NEW(arena, Item, 1);
    Record *env = NEW(arena, Record, 1);
    *item = (Item){.name = closure->qualified,
                   .node = entry->node,
                   .module = entry->module,
                   .value.record = env,
                   .at = entry->node->first};
    *env = (Record){.name = closure->qualified,
                    .item = item,
                    .closure = closure,
                    .members = NEW(arena, Member, count),
                    .count = count,
                    .state = COMPLETE};
    env->members[0] = (Member){.name = "status", .type = lent_status};
    if (cases->slot != SIZE_MAX) {
        env->members[1] = (Member){.name = "test", .type = cases->type, .index = 1};
    }
    (void)layout_fields(env);
    const Type ty = {.kind = STRUCT_TYPE, .name = env->name, .data.record = env};
    const Type reference = reference_to(arena, MUT_REF, ty);
    closure->arity = 1;
    closure->params = NEW(arena, Binding, 1);
    *closure->params = (Binding){.type = reference, .function = closure, .slot = 1};
    const Operand input = temporary(&body, reference);
    const Operand captures = pointed_to(arena, input);
    const Operand result = project(arena, captures, &env->members[0]);

    Operand *fields = NEW(arena, Operand, count);
    fields[0] = moved_temporary(b, lent_status);
    if (cases->slot != SIZE_MAX) {
        fields[1] = *cases;
        *cases = project(arena, captures, &env->members[1]);
        cases->moving = false;
    }
    const Operand made = temporary(b, ty);
    const Operand borrowed = moved_temporary(b, reference);
    Operand *job = one_arg(b, moved_temporary(b, runtime->params[0].type));
    const Operand unit = temporary(b, runtime->result);
    const Operand status_value = {.slot = 0, .type = status_type};
    status(b, status_value, 0);
    lend(b, status_value, fields[0]);
    emit(b, (Instruction){
                .kind = ASSEMBLE, .dest = made.slot, .args = fields, .at = source(b, CLOSURE, ty)});
    lend(b, made, borrowed);
    emit(b, (Instruction){.kind = ERASE_TYPE,
                          .dest = job->slot,
                          .args = (Operand[1]){borrowed},
                          .at = source(b, ERASE, job->type)});
    BasicBlock *done = fresh(b);
    invoke(b, runtime, job, unit.slot, done);
    place(b, done);
    emit(b, (Instruction){.kind = RET});
    finish_body(checked, closure);
    *b = body;
    return pointed_to(arena, result);
}

static Function *start_entry(Checked *checked, Function *entry) {
    const bool test = entry->node->kind == N_TEST;
    const bool result = is_lang(entry->result, LI_RESULT);
    if (!test && !entry->waits && !entry->arity && !result) {
        return entry;
    }
    if (entry->invalid || entry->module->syntax->error_count || !entry->body ||
        entry->generics.count != entry->effects.direct) {
        return NULL;
    }
    Function *failed = NULL;
    if (result) {
        failed = lang_function(checked, LI_MAIN_FAILED);
        if (!failed || failed->arity != 1 || !reference(failed->params[0].type) ||
            element_of(failed->params[0].type)->kind != DYN_TYPE) {
            return NULL;
        }
    }
    Arena *arena = checked->program->arena;
    Generics g = fresh_arguments(arena, entry->generics);
    for (size_t j = 0; j < entry->effects.count; j++) {
        if (!entry->start || entry->effects.items[j].passing != DIRECT_EFFECT) {
            return NULL;
        }
        g.args[j].type = entry->start->implementations[j];
    }
    Function *called = instance(checked, entry, g);
    if (test && (entry->package->role != ROLE_BUILT || !test_present(entry) ||
                 tag_of(entry->node, R_KIND) != V_TEST)) {
        return NULL;
    }
    const char *name = test ? combine(arena, entry->name, ".start", "") : "start";
    Builder b = {0};
    Function *start = begin(&b, checked, entry, name, primitive("u8"));
    Operand cases = {.slot = SIZE_MAX};
    if (test) {
        const Text text = spelling(entry->module->syntax, token_of(entry->node, R_NAME));
        const char *module = module_path(arena, entry->module);
        Test *run = &entry->start->test;
        run->name = combine(arena, module, ": ", copy_text(arena, text));
        if (run->count || run->draws) {
            const Type type = lang_function(checked, LI_MADE_VALUE)->params[2].type;
            cases = temporary(&b, type);
            start->arity = 1;
            start->params = NEW(arena, Binding, 1);
            *start->params = (Binding){.type = type, .function = start, .slot = cases.slot};
        }
    }
    Operand dest = {.slot = 0, .type = start->result};
    if (entry->waits) {
        dest = start_job(&b, entry, &cases);
    }
    Operand value = temporary(&b, called->result);
    start_call(&b, called, cases, value);
    if (result) {
        fallible(&b, dest, value, failed);
    } else {
        success(&b, dest, value);
    }
    if (result || test || entry->waits) {
        finish_body(checked, start);
    }
    return cases.slot != SIZE_MAX ? start_cases(checked, entry, start) : start;
}
typedef struct {
    size_t first, count;
} TestRuns;

static void start_tests(Checked *checked, const Test *runs, size_t count) {
    Function *first = runs[0].start;
    const Span span = token_of(first->node, R_NAME)->span;
    const Lang needed[] = {LI_IS_TEST, LI_NO_TEST};
    for (size_t i = 0; i < sizeof(needed) / sizeof(*needed); ++i) {
        if (!checked->lang.items[needed[i]]) {
            if (first->package->library != LIBRARY_CORE) {
                (void)require_lang(first->module->syntax, &checked->lang, needed[i], span,
                                   "a run of the tests calls");
            }
            return;
        }
    }
    Function *select = lang_function(checked, LI_IS_TEST);
    Function *missing = lang_function(checked, LI_NO_TEST);
    if (select->arity != 1 || missing->arity) {
        return;
    }
    Builder b = {0};
    Function *start = begin(&b, checked, first, "tests.start", primitive("u8"));
    Operand yes = temporary(&b, select->result);
    BasicBlock *done = fresh(&b);
    for (size_t i = 0; i < count; ++i) {
        Function *test = runs[i].start;
        BasicBlock *choose = fresh(&b);
        BasicBlock *run = fresh(&b);
        BasicBlock *next = fresh(&b);
        Operand *arg = one_arg(&b, text_arg(&b, runs[i].name, select->params[0].type));
        invoke(&b, select, arg, yes.slot, choose);
        place(&b, choose);
        branch(&b, yes, 1, run, next);
        place(&b, run);
        invoke(&b, test, NULL, 0, done);
        place(&b, next);
    }
    invoke(&b, missing, NULL, 0, done);
    place(&b, done);
    emit(&b, (Instruction){.kind = RET});
    finish_body(checked, start);
}
static bool test_definition(const Function *f) {
    return f->node->kind == N_TEST && !f->origin && !f->mir;
}
const Lang of_backend[OF_BACKEND_COUNT] = {
    LI_RUNTIME_START,        LI_RUNTIME_PANIC_LOCK,  LI_RUNTIME_PANIC,      LI_RUNTIME_FAULT,
    LI_RUNTIME_LOCK,         LI_RUNTIME_UNLOCK,      LI_RUNTIME_ALLOC,      LI_RUNTIME_FREE,
    LI_RUNTIME_COPY,         LI_RUNTIME_RANDOM,      LI_RUNTIME_THREAD,     LI_RUNTIME_CHILD,
    LI_RUNTIME_START_THREAD, LI_START_LINKED_THREAD, LI_WAIT_LINKED_THREAD,
};
void start_entries(Checked *checked) {
    bool is_started = false;
    for (Package *p = checked->program->packages; p; p = p->next) {
        if (p->entry) {
            p->entry = start_entry(checked, p->entry);
            is_started = true;
            if (p->role == ROLE_BUILT) {
                checked->entry = p->entry;
            }
        }
    }
    if (program_has_error(checked->program)) {
        return;
    }
    Arena *arena = checked->program->arena;
    const size_t count = checked->program->package_count;
    TestRuns *packages = NEW(arena, TestRuns, count);
    memset(packages, 0, count * sizeof(*packages));
    for (const Function *f = checked->functions; f; f = f->next) {
        if (test_definition(f)) {
            ++packages[f->package->index].count;
        }
    }
    size_t total = 0;
    for (size_t i = 0; i < count; ++i) {
        const size_t first = total;
        total += packages[i].count;
        packages[i] = (TestRuns){.first = first};
    }
    if (is_started || total) {
        for (size_t i = 0; i < OF_BACKEND_COUNT; ++i) {
            (void)lang_function(checked, of_backend[i]);
        }
    }
    if (!total) {
        return;
    }
    // Starting a test may instantiate more functions. Gather the original tests
    // first, then visit the modules in package load order.
    Function **tests = (Function **)NEW(arena, Function *, total);
    for (Function *f = checked->functions; f; f = f->next) {
        if (test_definition(f)) {
            TestRuns *part = &packages[f->package->index];
            tests[part->first + part->count++] = f;
        }
    }
    Test *runs = NEW(arena, Test, total);
    for (size_t i = 0; i < count; ++i) {
        TestRuns *part = &packages[i];
        size_t kept = 0;
        for (size_t j = 0; j < part->count; ++j) {
            Function *test = tests[part->first + j];
            Function *start = start_entry(checked, test);
            if (start) {
                Test *run = &runs[part->first + kept++];
                *run = test->start->test;
                run->start = start;
            }
        }
        part->count = kept;
    }
    for (size_t i = 0; i < count; ++i) {
        const TestRuns part = packages[i];
        if (part.count) {
            start_tests(checked, &runs[part.first], part.count);
        }
    }
}
