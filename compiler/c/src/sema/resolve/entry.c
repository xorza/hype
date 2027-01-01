#include "entry.h"
#include "asked_std.h"
#include "base/arena.h"
#include "checker.h"
#include "generics.h"
#include "lang.h"
#include "manifest/manifest.h"
#include "marker_kind.h"
#include "on_demand.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/callable.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/stated.h"
#include "sema/types/type.h"
#include "sema/types/variance.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "when.h"

static void main_error(Checker *c, Span at, Type error) {
    const char *why = "the error `main` returns is printed by";
    const Item *show = require_lang(c->syntax, &c->checked->lang, LI_SHOW, at, why);
    if (!show || !require_lang(c->syntax, &c->checked->lang, LI_MAIN_FAILED, at, why)) {
        return;
    }
    const char *message = NULL;
    if (must_close(error)) {
        message = COMBINE(c->arena, "the error `main` returns is dropped once it is printed, and `",
                          error.name, "` is must-close");
    } else {
        const Bound goal = goal_for(c->arena, show->value.trait, error);
        if (select_impl(c->arena, &goal).kind != MISSING) {
            return;
        }
        message = COMBINE(c->arena, "the error `main` returns is printed, and `", error.name,
                          "` has no impl of `Show`");
    }
    diagnose(c->syntax, (Problem){.span = at, .text = message});
}

// What the `main` of a program without `std` needs of it, or null. A `core` that takes the place of
// the compiler's has itself what it serves of a program.
static const char *lacking(const Checker *c, const Function *f, bool heap, bool fails) {
    const Program *program = c->checked->program;
    const bool has = program->library[LIBRARY_STD]
                         ? holds_std(program, f->package)
                         : program->library[LIBRARY_CORE]->role != ROLE_EMBEDDED;
    return has        ? NULL
           : heap     ? "the heap that `main` takes is given"
           : fails    ? "the error `main` returns is printed"
           : f->waits ? "a `main` that may wait is run"
                      : NULL;
}

static bool stated_cases(Checker *c, const Node *test, uint32_t *count) {
    for (const Node *a = child(test, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(c->syntax, a) != MARK_CASES) {
            continue;
        }
        const Node *arg = child_if_any(required(a, R_VALUE), R_ARGS);
        if (arg && !arg->next) {
            Argument value = {0};
            if (!read_generic_value(c, arg, primitive("u32"), &value)) {
                return false;
            }
            if (value.bits) {
                *count = (uint32_t)value.bits;
                return true;
            }
        }
        check_error(
            c, a,
            "`@cases` takes how many times the test runs, one number from 1 on: `@cases(100)`");
        return false;
    }
    return true;
}

static void value_is_made(Checker *c, const Node *param, Type type) {
    const Function *make = lang_function(c->checked, LI_MADE_VALUE);
    if (make->unread_signature || make->generics.count != 1) {
        return;
    }
    Generics args = fresh_arguments(c->arena, make->generics);
    args.args[0].type = type;
    for (const Bound *bound = args.params[0]->bounds; bound; bound = bound->next) {
        const Bound asked = asked_by(c->arena, bound, args);
        if (select_bound(c->arena, &asked).kind == MISSING) {
            check_error(c, param,
                        COMBINE(c->arena, "a test is given a value that is made and shown, and `",
                                type.name, "` has no impl of `", asked.trait->item->name, "`"));
            return;
        }
    }
}

static bool defaults(Checker *c, const Function *f, const char *entry, Span at,
                     const Function *cases) {
    Start *start = f->start;
    start->implementations = NEW(c->arena, Type, f->effects.count);
    bool whole = true;
    for (size_t i = 0; i < f->effects.count; ++i) {
        start->implementations[i] = (Type){0};
        const UsedEffect *use = &f->effects.items[i];
        const char *name = use->trait->item->name;
        if (use->passing == TABLE_EFFECT) {
            diagnose(
                c->syntax,
                (Problem){.span = at,
                          .text = COMBINE(c->arena, entry, " starts with one implementation of `",
                                          name, "`, and uses it as `impl ", name, "`")});
            whole = false;
            continue;
        }
        if (cases) {
            const Type type = cases->result;
            const Bound goal = goal_for(c->arena, use->trait, type);
            if (select_impl(c->arena, &goal).kind != MISSING) {
                start->implementations[i] = type;
                start->test.draws = true;
                continue;
            }
        }
        if (use->trait->initial) {
            start->implementations[i] = use->trait->initial->header.args.args[0].type;
        } else {
            diagnose(c->syntax,
                     (Problem){.span = at,
                               .text = COMBINE(
                                   c->arena, entry, " uses `", name, "`, and no impl of `", name,
                                   "` is marked `@default`, which the program would start with")});
            whole = false;
        }
    }
    return whole;
}

void check_entry(Checker *c, Function *f, const Token *at) {
    const bool main = f->node->kind != N_TEST;
    const bool bench = !main && tag_of(f->node, R_KIND) == V_BENCH;
    if (main) {
        if (!require_unconditional(f->module, at)) {
            return;
        }
        f->package->entry = f;
    }
    const LangItems *lang = &c->checked->lang;
    const Function *timer = bench ? lang_function(c->checked, LI_BENCH_OF) : NULL;
    if (bench && !timer) {
        // Of the program, and so told once, whatever the bench is.
        if (!c->checked->untimed) {
            (void)require_lang(c->syntax, lang, LI_BENCH_OF, at->span,
                               "what times a bench is made by");
            c->checked->untimed = true;
        }
        return;
    }
    if (f->unread_signature || holds_unknown(f)) {
        return;
    }
    f->start = NEW(c->arena, Start, 1);
    *f->start = (Start){0};
    Test *run = &f->start->test;
    if (!main && !bench && !stated_cases(c, f->node, &run->count)) {
        return;
    }
    const char *entry = main ? "`main`" : bench ? "a bench" : "a test";
    size_t timers = 0, heaps = 0;
    for (size_t i = 0; i < f->arity; ++i) {
        const Type ty = f->params[i].type;
        if (timer && same_type(ty, timer->result)) {
            ++timers;
        } else if (is_lang(ty, LI_HEAP)) {
            ++heaps;
        }
    }
    const bool values = f->arity > timers + heaps;
    const bool takes = heaps <= 1 && timers == (bench ? 1U : 0U) && (!values || run->count);
    const bool result = is_lang(f->result, LI_RESULT);
    const Type value = result ? success_type(f->result) : f->result;
    const bool ends = !main || value.kind == UNIT || same_type(value, primitive("u8"));
    if (!takes || !ends) {
        const char *why =
            main    ? "`main` takes the heap, `heap: Heap`, or nothing, and "
                      "returns nothing, a `u8` or a `Result` of either"
            : bench ? "a bench takes what times it, `bench: Bench`, and may take the heap, "
                      "`heap: Heap`"
                    : "a test takes the heap, `heap: Heap`, and values made by "
                      "chance where `@cases(100)` stands above it";
        diagnose(c->syntax, (Problem){.span = at->span, .text = why});
    }
    const char *needs = main ? lacking(c, f, heaps, ends && result) : NULL;
    if (needs) {
        diagnose(c->syntax, (Problem){.span = at->span,
                                      .text = COMBINE(
                                          c->arena, needs,
                                          " by `std`, which no package of the program asks for: "
                                          "`dependencies: (std: Compiler)` in its manifest does")});
        f->start = NULL;
        return;
    }
    if (ends && result) {
        main_error(c, at->span, record_of(f->result)->members[1].type);
    }
    const bool given = !heaps || require_lang(c->syntax, lang, LI_RUNTIME_ALLOC, at->span,
                                              main    ? "the heap that `main` takes is given by"
                                              : bench ? "the heap that a bench takes is given by"
                                                      : "the heap that a test takes is given by");
    const bool runs = !f->waits || require_lang(c->syntax, lang, LI_RUNTIME_RUN, at->span,
                                                main    ? "a `main` that may wait is run by"
                                                : bench ? "a bench that may wait is run by"
                                                        : "a test that may wait is run by");
    if (!given || !runs) {
        f->start = NULL;
        return;
    }
    const Function *cases = !main && !bench ? lang_function(c->checked, LI_TEST_CASES) : NULL;
    if (!defaults(c, f, entry, at->span, cases) || (!run->draws && !run->count)) {
        return;
    }
    const Lang needed[] = {LI_TEST_CASES, LI_NEXT_CASE, LI_MADE_VALUE};
    for (size_t i = 0; i < sizeof(needed) / sizeof(*needed); ++i) {
        if (!require_lang(c->syntax, lang, needed[i], at->span, "the cases of a test are run by")) {
            return;
        }
    }
    const Node *p = child(f->node, R_PARAMS);
    for (size_t i = 0; i < f->arity; ++i, p = p->next) {
        if (!is_lang(f->params[i].type, LI_HEAP)) {
            value_is_made(c, p, f->params[i].type);
        }
    }
    if (!run->draws && !values && takes) {
        diagnose(c->syntax, (Problem){.span = at->span,
                                      .text = "each run of the test is alike: it takes no value "
                                              "beside the heap, and names no `Random`"});
    }
}
