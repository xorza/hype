#include "entry.h"
#include "instance.h"
#include "lower.h"
#include "traits.h"
#include <string.h>

static void entry_error(Checker *c, Function *f, Span at, Type error) {
    const char *entry = f->node->kind == N_TEST ? "a test" : "`main`";
    const char *prefix = combine(c->arena, "the error ", entry, " returns is ");
    const char *why = combine(c->arena, prefix, "printed by", "");
    const Item *show = require_lang(c->syntax, &c->checked->lang, LI_SHOW, at, why);
    if (!show || !require_lang(c->syntax, &c->checked->lang, LI_MAIN_FAILED, at, why)) {
        return;
    }
    const char *message = NULL;
    if (must_close(error)) {
        message =
            combine(c->arena, "dropped once it is printed, and `", error.name, "` is must-close");
    } else {
        const Bound goal = goal_for(c->arena, show->value.trait, error);
        if (select_impl(c->arena, &goal).kind != MISSING) {
            return;
        }
        message = combine(c->arena, "printed, and `", error.name, "` has no impl of `Show`");
    }
    diagnose(c->syntax, (Problem){.span = at, .text = combine(c->arena, prefix, message, "")});
}
void check_entry(Checker *c, Function *f, const Token *at) {
    const bool test = f->node->kind == N_TEST;
    const bool heap = f->arity == 1 && is_lang(f->params[0].type, LI_HEAP);
    const bool result = is_lang(f->result, LI_RESULT);
    const Type value = result ? success_type(f->result) : f->result;
    const bool status = !test && same_type(value, primitive("u8"));
    if ((f->arity && !heap) || (!status && value.kind != UNIT && value.kind != UNKNOWN)) {
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = test ? "a test takes the heap, `heap: Heap`, or nothing, and "
                                          "returns nothing or a `Result` of nothing"
                                        : "`main` takes the heap, `heap: Heap`, or nothing, and "
                                          "returns nothing, a `u8` or a `Result` of either"});
    } else if (result && value.kind != UNKNOWN) {
        entry_error(c, f, at->span, f->result.record->members[1].type);
    }
    if (!test && f->package->built) {
        c->checked->entry = f;
    }
}

static Operand storage(Builder *b, Type type) {
    return (Operand){.type = type, .slot = add_local(b->arena, b->mir, type, NULL)};
}
static Function *begin(Builder *b, Checked *checked, const Function *entry, const char *name) {
    Arena *arena = checked->program->arena;
    Function *start = NEW(arena, Function, 1);
    *start = (Function){.module = entry->module,
                        .package = entry->package,
                        .node = entry->node,
                        .name = name,
                        .qualified = qualified_name(arena, checked, entry->module, name),
                        .result = primitive("u8"),
                        .mir = NEW(arena, Mir, 1)};
    *start->mir = (Mir){0};
    enqueue(checked, start);
    *b = (Builder){.arena = arena, .function = start, .mir = start->mir, .checked = checked};
    (void)storage(b, start->result);
    place(b, fresh(b));
    return start;
}
static Expr *source(Builder *b, ExprKind kind, Type type) {
    Expr *e = NEW(b->arena, Expr, 1);
    *e = (Expr){.node = b->function->node, .kind = kind, .type = type};
    return e;
}
static void invoke(Builder *b, Function *f, Operand *args, size_t dest, BasicBlock *next) {
    Expr *at = source(b, CALL, f->result);
    at->value.callee = f;
    emit(b, (Instruction){.kind = INVOKE,
                          .dest = dest,
                          .callee = f,
                          .args = args,
                          .arity = f->arity,
                          .at = at,
                          .target = next});
}
static void status(Builder *b, uint64_t value) {
    emit(b, (Instruction){.kind = COPY,
                          .dest = 0,
                          .left = {.type = b->function->result, .slot = SIZE_MAX, .value = value}});
}
static void success(Builder *b, Operand value) {
    if (value.type.kind == UNIT) {
        status(b, 0);
    } else {
        value.moving = true;
        emit(b, (Instruction){.kind = COPY, .dest = 0, .left = value});
    }
    emit(b, (Instruction){.kind = RET});
}
static void lend(Builder *b, Operand value, Operand dest) {
    emit(b, (Instruction){.kind = ADDRESS,
                          .dest = dest.slot,
                          .left = value,
                          .at = source(b, BORROW, dest.type)});
}
static void fallible(Builder *b, Operand result, Function *failed) {
    const Record *r = result.type.record;
    Operand tag = storage(b, tag_type(r));
    emit(b, (Instruction){.kind = DISCRIMINANT, .left = result, .dest = tag.slot});
    BasicBlock *ok = fresh(b);
    BasicBlock *err = fresh(b);
    emit(b, (Instruction){.kind = SWITCH, .left = tag, .target = ok, .other = err});
    place(b, ok);
    success(b, project(b->arena, result, &r->members[0]));
    place(b, err);
    Operand error = project(b->arena, result, &r->members[1]);
    error.moving = false;
    Operand ref = storage(b, reference_to(b->arena, SHARED_REF, error.type));
    lend(b, error, ref);
    Operand *shown = NEW(b->arena, Operand, 1);
    *shown = storage(b, failed->params[0].type);
    emit(b, (Instruction){.kind = ERASE_TYPE,
                          .left = ref,
                          .dest = shown->slot,
                          .at = source(b, ERASE, shown->type)});
    Operand unit = storage(b, failed->result);
    BasicBlock *drop = fresh(b);
    invoke(b, failed, shown, unit.slot, drop);
    place(b, drop);
    BasicBlock *done = fresh(b);
    emit(b, (Instruction){.kind = DESTROY,
                          .left = {.type = error.type},
                          .dest = error.slot,
                          .field = error.field,
                          .target = done});
    place(b, done);
    status(b, 1);
    emit(b, (Instruction){.kind = RET});
}
static Function *start_entry(Checked *checked, Function *entry) {
    const bool test = entry->node->kind == N_TEST;
    const bool result = is_lang(entry->result, LI_RESULT);
    if (!test && !entry->arity && !result) {
        return entry;
    }
    if (entry->invalid || entry->module->syntax.error_count || !entry->body ||
        entry->generics.count != entry->effects.direct) {
        return NULL;
    }
    Function *failed = NULL;
    if (result) {
        const Item *item = checked->lang.items[LI_MAIN_FAILED];
        if (!item) {
            return NULL;
        }
        failed = item->value.function;
        if (failed->arity != 1 || !reference(failed->params[0].type) ||
            failed->params[0].type.element->kind != DYN_TYPE) {
            return NULL;
        }
    }
    Arena *arena = checked->program->arena;
    Generics g = fresh_arguments(arena, entry->generics);
    for (size_t j = 0; j < entry->effects.count; j++) {
        const UsedEffect *use = &entry->effects.items[j];
        if (!use->trait->initial || use->passing != DIRECT_EFFECT) {
            return NULL;
        }
        g.args[j].type = use->trait->initial->header.args.args[0].type;
    }
    Function *called = function_instance(arena, entry, g);
    const char *name = test ? combine(arena, entry->name, ".start", "") : "start";
    Builder b;
    Function *start = begin(&b, checked, entry, name);
    Operand value = storage(&b, called->result);
    Operand *args = NEW(arena, Operand, called->arity);
    for (size_t j = 0; j < called->arity; j++) {
        const Type type = called->params[j].type;
        args[j] = storage(&b, type);
        if (reference(type)) {
            lend(&b, storage(&b, *type.element), args[j]);
        }
        args[j].moving = true;
    }
    BasicBlock *returned = fresh(&b);
    invoke(&b, called, args, value.slot, returned);
    place(&b, returned);
    if (result) {
        fallible(&b, value, failed);
    } else {
        success(&b, value);
    }
    if (result || test) {
        finish_body(checked, start);
    }
    return start;
}
static Operand *test_name(Builder *b, const Function *test, Type type) {
    const Text name = spelling(&test->module->syntax, token_of(test->node, R_NAME));
    char *module = copy_text(b->arena, (Text){test->module->name, strlen(test->module->name)});
    for (char *s = module; *s; s++) {
        if (*s == '/') {
            *s = '.';
        }
    }
    const char *text = combine(b->arena, module, ": ", copy_text(b->arena, name));
    Expr *literal = source(b, LITERAL, type);
    literal->value.text = (Text){text, strlen(text)};
    Operand *arg = NEW(b->arena, Operand, 1);
    *arg = operand(b, literal);
    return arg;
}
static void start_tests(Checked *checked, Function *first) {
    const Span span = token_of(first->node, R_NAME)->span;
    const Lang needed[] = {LI_IS_TEST, LI_NO_TEST};
    for (size_t i = 0; i < sizeof(needed) / sizeof(*needed); ++i) {
        if (!checked->lang.items[needed[i]]) {
            if (first->package != checked->program->core) {
                (void)require_lang(&first->module->syntax, &checked->lang, needed[i], span,
                                   "a run of the tests calls");
            }
            return;
        }
    }
    Function *select = checked->lang.items[LI_IS_TEST]->value.function;
    Function *missing = checked->lang.items[LI_NO_TEST]->value.function;
    if (select->arity != 1 || missing->arity) {
        return;
    }
    Builder b;
    Function *start = begin(&b, checked, first, "tests.start");
    Operand yes = storage(&b, select->result);
    BasicBlock *done = fresh(&b);
    for (Function *test = first; test; test = test->next_body) {
        BasicBlock *choose = fresh(&b);
        BasicBlock *run = fresh(&b);
        BasicBlock *next = fresh(&b);
        Operand *arg = test_name(&b, test, select->params[0].type);
        invoke(&b, select, arg, yes.slot, choose);
        place(&b, choose);
        emit(&b, (Instruction){
                     .kind = SWITCH, .left = yes, .target = run, .other = next, .case_value = 1});
        place(&b, run);
        invoke(&b, test, NULL, 0, done);
        place(&b, next);
    }
    BasicBlock *fail = fresh(&b);
    Operand unit = storage(&b, missing->result);
    invoke(&b, missing, NULL, unit.slot, fail);
    place(&b, fail);
    status(&b, 1);
    jump(&b, done);
    place(&b, done);
    emit(&b, (Instruction){.kind = RET});
    finish_body(checked, start);
}
void start_entries(Checked *checked) {
    if (checked->entry) {
        checked->entry = start_entry(checked, checked->entry);
    }
    for (const Package *p = checked->program->packages; p; p = p->next) {
        if (p->manifest.syntax.error_count) {
            return;
        }
        for (const Module *m = p->modules; m; m = m->next) {
            if (m->syntax.error_count) {
                return;
            }
        }
    }
    Function *first = NULL;
    Function **end = checked->tail;
    for (Function **p = &checked->functions; p != end; p = &(*p)->next) {
        Function *f = *p;
        if (f->node->kind != N_TEST || !f->package->built || f->origin || f->mir) {
            continue;
        }
        if (first && first->package != f->package) {
            start_tests(checked, first);
            first = NULL;
        }
        Function *start = start_entry(checked, f);
        if (!first) {
            first = start;
        }
    }
    if (first) {
        start_tests(checked, first);
    }
}
