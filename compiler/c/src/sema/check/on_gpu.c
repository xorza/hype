#include "on_gpu.h"
#include "base/arena.h"
#include "dispatch.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/started.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <stddef.h>
#include <string.h>

#define NO_GPU_STACK ", and a GPU has no stack for that: a loop does the same"

// Whether a `type` is another name for a place, and no value.
static bool names_place(Type type) {
    return reference(type) || is_lang(type, LI_GPU_GROUP) || is_lang(type, LI_GPU_RAY_QUERY);
}

// Whether a `type` is the way of a ray, the one name for a place that a `gpu fn` gives: that of
// what it made.
static bool is_query(Type type) {
    return is_lang(type, LI_GPU_RAY_QUERY);
}

// The type that a reference `type` leads to, and any other itself.
static Type referred(Type type) {
    while (reference(type)) {
        type = *element_of(type);
    }
    return type;
}

// What a value of `type` lacks by itself, whatever it holds. What is another name for a place is a
// parameter of a `gpu fn`, and nothing holds it.
static GpuLack own_lack(Type type) {
    switch ((TypeKind)type.kind) {
    case SIGNED:
    case UNSIGNED:
        if (address_sized(type) || (type.kind == SIGNED && !strcmp(type.name, "isize"))) {
            return GPU_SIZE;
        }
        return type.bits == 8 || type.bits == 16 || type.bits == 32 || type.bits == 64
                   ? GPU_HAS
                   : GPU_MISSING;
    case FLOAT:
        return type.bits == 64 ? GPU_MISSING : GPU_HAS;
    case CHARACTER:
    case STR_TYPE:
    case DYN_TYPE:
    case FUNCTION_TYPE:
    case EXTERN_FUNCTION:
    case SLICE_TYPE:
    case SHARED_REF:
    case MUT_REF:
    case RAW_PTR:
    case MUT_PTR:
        return GPU_MISSING;
    case STRUCT_TYPE:
    case ENUM_TYPE:
        return is_closure(type) || names_place(type) ? GPU_MISSING
               : has_destructor(type)                ? GPU_DESTROYED
                                                     : GPU_HAS;
    case UNKNOWN:
    case UNIT:
    case NEVER:
    case BOOLEAN:
    case TYPE_PARAM:
    case TUPLE_TYPE:
    case ARRAY_TYPE:
    case UNBOUND_INT:
    case INFER_TYPE:
    case UNBOUND_FLOAT:
        break;
    }
    return GPU_HAS;
}

// What a value of `type` lacks, for the type `held`, itself or the first that it holds by value.
// Each record is asked of once, as one may hold another any number of times.
static GpuLack lack_of(Type type, Type *held) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    Record *r = whole_record(type);
    if (!r) {
        *held = type;
        return type.kind == UNKNOWN ? GPU_IN_ERROR : own_lack(type);
    }
    if (r->gpu == GPU_UNASKED) {
        r->gpu = r->invalid_fields ? GPU_IN_ERROR : own_lack(type);
        r->gpu_held = type;
        for (size_t i = 0; i < r->count && r->gpu != GPU_IN_ERROR; ++i) {
            Type inner;
            const GpuLack lack = lack_of(r->members[i].type, &inner);
            if (lack == GPU_IN_ERROR || r->gpu == GPU_HAS) {
                r->gpu = lack;
                r->gpu_held = inner;
            }
        }
    }
    *held = r->gpu_held;
    return r->gpu;
}

// Whether a type in `e` has an error in its fields, so that nothing is known of what it holds.
static bool in_error(const Expr *e) {
    Type type = e->type, held;
    while (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE) {
        type = *element_of(type);
    }
    bool found = lack_of(type, &held) == GPU_IN_ERROR ||
                 (e->kind == ARM && e->value.arm->guard && in_error(e->value.arm->guard));
    for (const Expr *part = e->first; part && !found; part = part->next) {
        found = in_error(part);
    }
    return found;
}

// Tells of what a value of `type` at `at` lacks, or what one that it refers to does. Gives whether
// it lacks anything. A `Group` is a name for memory of its own, whose values are asked.
static bool tell_type(Checker *c, Type type, Span at, bool telling) {
    type = referred(type);
    if (is_query(type)) {
        return false;
    }
    Type held;
    const GpuLack lack = lack_of(
        is_lang(type, LI_GPU_GROUP) ? named_record(type)->generics.args[0].type : type, &held);
    if (lack == GPU_HAS || lack == GPU_IN_ERROR) {
        return false;
    }
    if (telling) {
        const bool own = same_type(type, held);
        const char *text =
            COMBINE(c->arena, "no `gpu fn` has ", type_phrase(c->arena, type),
                    own ? "" : ", as it holds ", own ? "" : type_phrase(c->arena, held),
                    lack == GPU_DESTROYED     ? ", which has to be destroyed"
                    : own && lack == GPU_SIZE ? ": it counts by `u32`"
                                              : "");
        diagnose(c->syntax, (Problem){.span = at, .text = text});
    }
    return true;
}

// Whether `f` is the operator of a number, one that a parameter stands for too: each instance has
// the language's own.
static bool calls_operator(Checker *c, const Function *f) {
    if (!f->trait || !f->generics.count) {
        return false;
    }
    const Lang lang = f->trait->lang;
    const bool is_operator = (lang >= LI_ADD && lang <= LI_ORD) &&
                             !equals(spelling(f->module->syntax, token_of(f->node, R_NAME)), "cmp");
    const Type self = f->generics.args[0].type;
    return is_operator && (self.kind == SIGNED || self.kind == UNSIGNED || self.kind == FLOAT ||
                           self.kind == BOOLEAN || numbers_bounding(c, self) != LI_NONE ||
                           (self.kind == TYPE_PARAM && type_parameter(self)->unread_bound));
}

// Notes a call of `f` at `n`, or tells that no `gpu fn` makes it. Gives whether it is told.
static bool refuse_call(Checker *c, const Node *n, Function *f) {
    if (stage_of(f) == V_GPU) {
        GpuCall *call = NEW(c->arena, GpuCall, 1);
        *call = (GpuCall){.callee = f->origin ? f->origin : f,
                          .called = f,
                          .at = n,
                          .next = c->function->gpu_calls};
        c->function->gpu_calls = call;
        return false;
    }
    if (f->intrinsic == TEST_ASSERT || is_on_gpu(f->intrinsic) || calls_operator(c, f)) {
        return false;
    }
    const bool ends =
        f->intrinsic == ASSERT_TRUE || f->intrinsic == PANIC || f->intrinsic == NOT_IMPLEMENTED;
    check_error(c, n,
                COMBINE(c->arena, "`", (f->origin ? f->origin : f)->name,
                        ends ? "` ends a program, which no GPU does: `test_assert` says what a "
                               "`gpu fn` counts on, and the tests hold it to that"
                             : "` is no `gpu fn`, and a `gpu fn` calls nothing else"));
    return true;
}

static void tell_place(Checker *c, Type type, Span at) {
    if (is_query(type)) {
        diagnose(c->syntax,
                 (Problem){.span = at,
                           .text = "a `RayQuery` in a `gpu fn` is a name for the way of one ray: a "
                                   "parameter, a `let`, what a pattern binds or what a function "
                                   "gives by its last expression, and no `mut`, no type argument, "
                                   "no value of a `return`, an `=`, an `if` or a `match` and "
                                   "nothing that the sides of `|` bind"});
        return;
    }
    diagnose(
        c->syntax,
        (Problem){.span = at,
                  .text = COMBINE(
                      c->arena, reference(type) ? "a reference" : "a `Group`",
                      " in a `gpu fn` is another name for one place: a "
                      "parameter, a `let` or what a pattern binds, and no `mut`, no "
                      "result, no type argument, no value of an `if` or a `match` and nothing that "
                      "the sides of `|` bind")});
}

// Tells of a `RayQuery` or a `Group`, the `type`, that is made at `at`, or was as the program was
// compiled.
static void tell_made(Checker *c, Type type, Span at) {
    diagnose(
        c->syntax,
        (Problem){
            .span = at,
            .text = is_query(type)
                        ? "a `RayQuery` in a `gpu fn` is a name for the way of one ray: what sends "
                          "the ray gives it, and no value that a program makes is one"
                        : "a `Group` in a `gpu fn` is a name for memory that the threads of a "
                          "group share: the GPU gives it to what is started, and no value that a "
                          "program makes is one"});
}

// Tells of each name for a place that `pattern` binds where `chosen`, or that a side of an `|` in
// it does: each side binds the same.
static void hold_pattern(Checker *c, const Expr *pattern, bool chosen) {
    if (pattern->kind == BOUND) {
        const Binding *b = pattern->value.binding;
        const Type type = resolve_type(c->arena, b->type);
        if (chosen && names_place(type)) {
            tell_place(c, type, b->at->span);
        }
    } else if (pattern->kind == ALTERNATIVE) {
        hold_pattern(c, pattern->first, true);
    } else {
        for (const Expr *part = pattern->first; part; part = part->next) {
            hold_pattern(c, part, chosen);
        }
    }
}

// Refuses a call at `at` of `f`, a `gpu fn`, one of whose type arguments no GPU has or names a
// place. Its body is right for each that it is given, and may hold a value of it, or choose one by
// an `if`. Gives whether it is refused.
static bool refuse_args(Checker *c, const Function *f, Span at) {
    // The type that a trait's function is of is known where its `impl` is written.
    for (size_t i = f->trait ? 1 : 0; i < f->generics.count; ++i) {
        if (f->generics.params[i]->value_type.name) {
            continue;
        }
        const Type type = f->generics.args[i].type;
        if (names_place(type)) {
            tell_place(c, type, at);
            return true;
        }
        if (tell_type(c, type, at, true)) {
            return true;
        }
    }
    return false;
}

// Goes through `e`, whose place is what is asked for where `behind`. Gives whether something in it
// is told of, or is of a binding that is: what it is made of says it where the value of a type
// comes from, and nothing around that says it again.
static bool walk(Checker *c, const Expr *e, bool behind) {
    if (e->kind == BINDING) {
        return tell_type(c, e->type, (Span){0}, false);
    }
    if (e->kind == CALL && refuse_call(c, e->node, e->value.callee)) {
        return true;
    }
    const Expr *part = e->first;
    // What a pattern binds is of what it matches.
    if (e->kind == IS || e->kind == UNPACK) {
        hold_pattern(c, part, false);
        part = part->next;
    } else if (e->kind == ARM) {
        while (part->next) {
            hold_pattern(c, part, false);
            part = part->next;
        }
    }
    bool told = e->kind == ARM && e->value.arm->guard && walk(c, e->value.arm->guard, false);
    for (; part; part = part->next) {
        // What an index of a type of the program is.
        told = walk(c, part, e->kind == DEREF && pointer(part->type)) || told;
    }
    if (told || behind) {
        return told;
    }
    if ((e->kind == STRUCT || e->kind == GLOBAL) && names_place(referred(e->type))) {
        tell_made(c, referred(e->type), span_of(e->node));
        return true;
    }
    // Each function stands where it is called, and gives the query that is made there.
    if ((e->kind == IF || e->kind == MATCH || (e->kind == CALL && !is_query(e->type))) &&
        names_place(e->type)) {
        tell_place(c, e->type, span_of(e->node));
        return true;
    }
    const bool gives = e->kind == RETURN || (e->kind == BINARY && e->value.op >= V_ASSIGN);
    if (gives && e->first && is_query(e->first->type)) {
        tell_place(c, e->first->type, span_of(e->node));
        return true;
    }
    if (e->kind != ARM && e->kind != UNPACK && tell_type(c, e->type, span_of(e->node), true)) {
        return true;
    }
    return e->kind == CALL && stage_of(e->value.callee) == V_GPU &&
           refuse_args(c, e->value.callee, span_of(e->node));
}

// Tells what the parameters and the result of the function being checked are that no `gpu fn` takes
// or gives. One with no body may give a pointer, as `GpuIndex` has it.
static void hold_signature(Checker *c, const Function *f) {
    for (size_t i = 0; i < written_arity(f); ++i) {
        (void)tell_type(c, f->params[i].type, f->params[i].at->span, true);
    }
    const Node *ret = child_if_any(f->node, R_RET);
    if (!ret) {
        return;
    }
    if (names_place(f->result) && !is_query(f->result)) {
        tell_place(c, f->result, span_of(ret));
    } else {
        const bool place = !child(f->node, R_BODY) && pointer(f->result);
        (void)tell_type(c, place ? *element_of(f->result) : f->result, span_of(ret), true);
    }
}

// Whether a type that the function being checked takes or gives has an error in its fields.
static bool misread_signature(const Function *f) {
    Type held;
    bool wrong = lack_of(f->result, &held) == GPU_IN_ERROR;
    for (size_t i = 0; i < written_arity(f); ++i) {
        wrong = wrong || lack_of(f->params[i].type, &held) == GPU_IN_ERROR;
    }
    return wrong;
}

void hold_bodiless(Checker *c, const Function *f) {
    if (!misread_signature(f)) {
        hold_signature(c, f);
    }
}

bool hold_to_gpu(Checker *c) {
    const Function *f = c->function;
    const size_t before = c->syntax->problems.error_count;
    if (misread_signature(f) || in_error(f->body)) {
        return true;
    }
    hold_signature(c, f);
    for (const Binding *b = c->history; b; b = b->previous) {
        const Type type = resolve_type(c->arena, b->type);
        if (b->mutable && names_place(type)) {
            tell_place(c, type, b->at->span);
        }
    }
    (void)walk(c, f->body, false);
    return c->syntax->problems.error_count == before;
}

// Whether `from` is `to`, or calls lead from it there. `walk` is of no earlier question.
static bool leads_to(Function *from, const Function *to, size_t asked) {
    Function *open = from;
    from->gpu_asked = asked;
    from->next_gpu = NULL;
    while (open) {
        const Function *f = open;
        open = open->next_gpu;
        if (f == to) {
            return true;
        }
        for (const GpuCall *call = f->gpu_calls; call; call = call->next) {
            if (call->callee->gpu_asked != asked) {
                call->callee->gpu_asked = asked;
                call->callee->next_gpu = open;
                open = call->callee;
            }
        }
    }
    return false;
}

void tell_gpu_calls(Checked *checked) {
    size_t asked = 0;
    for (const Function *f = checked->functions; f; f = f->next) {
        const GpuCall *first = NULL;
        for (const GpuCall *call = f->gpu_calls; call; call = call->next) {
            if (call->callee->started != NOT_STARTED) {
                Syntax *s = f->module->syntax;
                diagnose(s, (Problem){.span = span_of(call->at),
                                      .text = calls_started(s->arena, call->callee,
                                                            call->callee->started)});
            }
            if ((!first || call->at->first < first->at->first) &&
                leads_to(call->callee, f, ++asked)) {
                first = call;
            }
        }
        if (first) {
            Syntax *s = f->module->syntax;
            const char *by =
                first->callee == f ? "" : COMBINE(s->arena, " by `", first->callee->name, "`");
            diagnose(s, (Problem){.span = span_of(first->at),
                                  .text = COMBINE(s->arena, "`", f->name, "` calls itself", by,
                                                  NO_GPU_STACK)});
        }
    }
}
