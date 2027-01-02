#include "check.h"
#include "compute.h"
#include "entry.h"
#include "finalize.h"
#include "frame.h"
#include "instantiate.h"
#include "reach.h"
#include "sema/borrowck/same_regions.h"
#include "sema/check/comptime.h"
#include "sema/check/expect.h"
#include "sema/check/expr.h"
#include "sema/check/fallible.h"
#include "sema/check/inference.h"
#include "sema/check/methods.h"
#include "sema/check/on_gpu.h"
#include "sema/check/reflection.h"
#include "sema/check/uniformity.h"
#include "sema/hir/hir.h"
#include "sema/mir/lower.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/notes.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/asked_std.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/circle.h"
#include "sema/resolve/conformance.h"
#include "sema/resolve/context.h"
#include "sema/resolve/declare.h"
#include "sema/resolve/effects.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/lang_shape.h"
#include "sema/resolve/made_functions.h"
#include "sema/resolve/marker.h"
#include "sema/resolve/named_values.h"
#include "sema/resolve/on_demand.h"
#include "sema/resolve/packages.h"
#include "sema/resolve/record.h"
#include "sema/resolve/requirements.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/sources.h"
#include "sema/resolve/traits.h"
#include "sema/resolve/type_name.h"
#include "sema/resolve/warnings.h"
#include "sema/resolve/when.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "sema/types/variance.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

// Does `visit` to each item of the program, with the `Checker` in its module.
static void each_item(Checked *checked, void (*visit)(Checker *c, Item *item)) {
    Checker c = {.checked = checked, .arena = checked->program->arena};
    for (const Package *p = checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c.syntax = m->syntax;
            c.module = m;
            for (Item *item = m->scope->first; item; item = item->next) {
                visit(&c, item);
            }
        }
    }
}
static bool declares_record(const Item *item) {
    return item->node->kind == N_STRUCT || item->node->kind == N_ENUM;
}
static void begin_item(Checker *c, Item *item) {
    if (declares_record(item)) {
        begin_record(c, item);
    } else if (item->node->kind == N_TRAIT || item->node->kind == N_EFFECT) {
        define_trait(c, item);
    }
}
static void read_set(Checker *c, Item *item) {
    if (item->node->kind == N_EFFECT_SET) {
        read_effect_set(c, item);
    }
}
static void read_supertraits(Checker *c, Item *item) {
    if (item->node->kind == N_TRAIT) {
        supertraits(c, item->value.trait);
    }
}
static void read_parameter_bounds(Checker *c, Item *item) {
    if (declares_record(item)) {
        const Generics generics = item->value.record->generics;
        Checker header = item_context(c->checked, item->module, generics,
                                      (Reading){.exposure = tag_of(item->node, R_VISIBILITY)});
        read_bounds(&header, generics, 0);
    }
}
static void read_record(Checker *c, Item *item) {
    if (declares_record(item) && item->value.record->state == UNREAD) {
        declare_fields(c, item->value.record);
    }
}
static void read_name(Checker *c, Item *item) {
    if (c->module->scope->package->role != ROLE_EMBEDDED && type_name(item)) {
        c->indirect = true;
        (void)named_type(c, item, item->node);
        c->indirect = false;
    }
}
static void read_defaults(Checker *c, Item *item) {
    if (!declares_record(item)) {
        return;
    }
    const Generics g = item->value.record->generics;
    for (size_t i = 0; i < g.count; i++) {
        if (child_if_any(g.params[i]->node, R_DEFAULT)) {
            (void)default_type(c, item, g.params[i]);
        }
    }
}
static void settle_record(Checker *c, Item *item) {
    if (declares_record(item)) {
        settle_fields(c, item->value.record);
    }
}
static void read_type_item(Checker *c, Item *item) {
    if (!declares_record(item)) {
        return;
    }
    if (item->value.record->generics.count) {
        (void)declared_type(c, item);
    }
    collect_defaults(c->checked, item->value.record);
}
static void reached(Checked *checked, Progress next) {
    assert(checked->progress + 1 == next);
    checked->progress = next;
}
static void settle_defaults(Checker *c, Item *item) {
    if (!declares_record(item)) {
        return;
    }
    const Generics g = item->value.record->generics;
    for (size_t i = 0; i < g.count; i++) {
        (void)settle_kept(c->checked, &g.params[i]->fallback);
    }
}
// Until every circle is told of, the parts of a field that is wrong say what it would hold.
static void hold_right_fields(Checker *c, Item *item) {
    (void)c;
    if (declares_record(item)) {
        const Record *record = item->value.record;
        for (size_t i = 0; i < record->count; ++i) {
            record->members[i].type = right_whole(record->members[i].type);
        }
    }
}
static void finish_declaration(Checker *c, Item *item) {
    if (declares_record(item) && item->value.record->size_report == AT_DECLARATION) {
        diagnose(c->syntax,
                 (Problem){.span = item->at->span,
                           .text = COMBINE(c->arena, "`", item->name,
                                           "` is too large: a value has less than 2^63 bytes")});
    }
    if (c->module->scope->package->role != ROLE_EMBEDDED && item->node->kind == N_COMPTIME_LET &&
        type_name(item)) {
        (void)named_type(c, item, item->node);
    }
}
// With the values that each names, once those may be computed.
static void read_associated(Checked *checked) {
    for (Implementation *impl = checked->blocks; impl; impl = impl->next_block) {
        for (Association *a = impl->associated; a; a = a->next) {
            (void)impl_type(impl, a);
        }
    }
}
bool check_declarations(Checked *checked) {
    Program *program = checked->program;
    if (!check_packages(program)) {
        return false;
    }
    Checker state = {.checked = checked, .arena = program->arena};
    Checker *c = &state;
    for (Package *p = program->packages; p; p = p->next) {
        if (p->role == ROLE_BUILT) {
            ++checked->built;
        }
    }
    checked->tail = &checked->functions;
    checked->block_tail = &checked->blocks;
    checked->default_tail = &checked->defaults;
    checked->body_tail = &checked->bodies;
    checked->constants.arena = c->arena;
    resolve(checked);
    read_conditions(checked);
    // A field can depend on the size of any other type. Read their declarations with
    // names in place of values, then compute each length in the types that need it.
    each_item(checked, begin_item);
    each_item(checked, read_set);
    each_item(checked, read_supertraits);
    settle_supertraits(c);
    reached(checked, SUPERTRAITS_READ);
    each_item(checked, read_parameter_bounds);
    // A field can use a constant of its own type or a type supplied by an impl.
    collect_functions(c);
    resolve_impls(c);
    Function *drop = method_named(checked, (Type){.kind = MUT_PTR}, "drop_in_place");
    if (drop) {
        signature(checked, drop);
        if (drop->intrinsic == PTR_DROP) {
            checked->drop_in_place = drop;
        }
    }
    each_item(checked, read_record);
    analyze_regions(program);
    reached(checked, REFERENCES_READ);
    settle_sources(checked);
    const LayoutOrder order = order_layouts(c);
    each_item(checked, read_defaults);
    reached(checked, HOLDINGS_READ);
    check_argument_uses(c);
    for (Function *f = checked->functions; f; f = f->next) {
        if ((f->node->kind == N_FN || f->node->kind == N_TEST) &&
            (child_if_any(f->node, R_GENERICS) || child(f->node, R_EFFECTS)) &&
            !is_brought(f->package) && !f->qualified) {
            Checker header = signature_context(checked, f);
            function_bounds(&header, f);
        }
    }
    read_associated(checked);
    // Before any value is computed.
    check_lang_shapes(checked);
    each_item(checked, read_name);
    prepare_substitution(checked);
    reached(checked, NAMES_READ);
    each_item(checked, read_name);
    for (size_t i = 0; i < order.count; i++) {
        Record *record = order.items[i];
        if (!record->generics.count) {
            (void)declared_type(c, record->item);
        }
    }
    // Before one with parameters is laid out as if it were a value: what a circle goes through is
    // an instance of it.
    each_item(checked, settle_record);
    each_item(checked, read_type_item);
    each_item(checked, settle_defaults);
    read_associated(checked);
    settle_argument_uses(c);
    settle_header_names(c);
    each_item(checked, finish_declaration);
    tell_circles(checked);
    each_item(checked, hold_right_fields);
    for (Function *f = checked->functions; f; f = f->next) {
        if (f->node->kind != N_COMPTIME_LET && (f->trait || f->implementation)) {
            signature(checked, f);
        }
    }
    verify_traits(c);
    reached(checked, IMPLS_READ);
    check_type_uses(c);
    // A body that is lowered calls these, and none names them.
    (void)lang_function(checked, LI_PANIC_AT);
    (void)lang_function(checked, LI_ASSERT_FAILED_AT);
    collect_markers(checked);
    compute_conditions(c);
    if (checked->lang.wrong) {
        return false;
    }
    hold_to_asked_std(program);
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            warn_unread_imports(m);
        }
    }
    return true;
}
static void check_program(Checked *checked) {
    Checker state = {.checked = checked, .arena = checked->program->arena};
    Checker *c = &state;
    check_associated_regions(checked);
    check_lone_functions(checked);
    check_bodies(checked, checked->functions);
    validate_markers(c);
    tell_gpu_calls(checked);
    for (const DefaultTaken *taken = checked->defaults; taken; taken = taken->next) {
        Function *method = taken->method;
        const Implementation *impl = taken->impl;
        // One of what the compiler brings is checked as it is reached.
        if (!method->reflecting || method->invalid ||
            method->generics.count != impl->header.args.count ||
            is_brought(impl->module->scope->package)) {
            continue;
        }
        Generics args = method->generics;
        args.args = impl->header.args.args;
        if (!valid_instance_arguments(args)) {
            continue;
        }
        Function *f = function_instance(c->arena, method, args);
        if (f->index == SIZE_MAX) {
            f->default_of = impl;
            f->called_at = impl->header.at;
            enqueue_instance(checked, f);
            (void)instantiate_body(checked, f);
            check_bodies(checked, f->next);
        }
    }
    Function **last = checked->tail;
    start_entries(checked);
    // What a start calls of the library.
    check_bodies(checked, *last);
}
void check_bodies(Checked *checked, Function *first) {
    for (Function *f = first; f; f = f->next) {
        if (!f->origin) {
            check_body(checked, f);
        }
    }
}
void check_body(Checked *checked, Function *f) {
    if (f->body || f->mir || f->checking) {
        return;
    }
    Checker context = {.checked = checked,
                       .arena = checked->program->arena,
                       .module = f->module,
                       .syntax = f->module->syntax};
    Checker *c = &context;
    if (f->constant) {
        compute_item(c, f->constant->item, f->node);
        return;
    }
    signature(checked, f);
    const Node *body = child_if_any(f->node, R_BODY);
    if (f->missing_body) {
        const size_t first = c->syntax->problems.count;
        missing_body(c->syntax, f->node);
        note_made(f, first);
        f->invalid = true;
        return;
    }
    if (!body && f->result.name && !f->unread_signature && stage_of(f) == V_GPU) {
        hold_bodiless(c, f);
        return;
    }
    if (!f->result.name || !body || f->unread_signature) {
        return;
    }
    // What is wrong with the fields of an instance is told of where a body takes or gives one.
    (void)whole_record(f->result);
    for (size_t i = 0; i < f->arity; ++i) {
        (void)whole_record(f->params[i].type);
    }
    const size_t first = c->syntax->problems.count;
    BodyCheck state = {0};
    f->checking = true;
    c->function = f;
    c->body = &state;
    c->generics = f->generics;
    c->syntax = f->module->syntax;
    c->module = f->module;
    c->turn = made_turns(c, f);
    // Of what a parameter with a refused name refers to nothing is told.
    for (size_t i = 0; i < f->arity; ++i) {
        f->invalid = f->invalid || f->params[i].invalid_name;
    }
    if (f->generics.count && !f->origin && reflects(c, body)) {
        // A dependency's permissions must not depend on who instantiates the function.
        for (size_t i = 0; i < f->effects.count; ++i) {
            note_effect_use(f, f->effects.items[i].trait->item, token_of(f->node, R_NAME)->span);
        }
        f->checking = false;
        f->reflecting = true;
        return;
    }
    if (f->origin) {
        f->reflecting = f->origin->reflecting;
    }
    // The source names no line that is passed.
    const size_t named = f->arity - (f->panics_at_caller ? 1U : 0U);
    c->history = c->bindings = named ? &f->params[named - 1] : NULL;
    const size_t before = c->syntax->problems.error_count;
    const Type given = is_run(f) ? unit_type() : f->result;
    Expect returned = expects(given, given.kind == UNIT ? DISCARD : RETURNED);
    returned.state = f->result.kind == UNKNOWN ? MISPLACED : SOUND;
    // A `T` that an instance has a `Result` for is none as it is written.
    f->gives = is_run(f) ? LI_NONE : form_of(f->origin ? f->origin->result : f->result);
    if (f->gives) {
        returned = end_expect(c);
    }
    f->body = check_as(c, body, returned);
    if (is_run(f)) {
        f->body->next = run_status(c, body, 0);
        f->body = make_expr(c, body, BLOCK, f->result, f->body);
    }
    const bool is_whole = settle_body(c);
    for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
        // What one with an error in it captures is not all known.
        if (inner->callable.threads != LOCAL_ONLY && !inner->invalid &&
            inner->params[0].type.kind != UNKNOWN) {
            const Type env = inner->params[0].type;
            (void)check_threads(c, inner->node, without_reference(env), inner->callable.threads);
        }
    }
    f->invalid = f->invalid || !is_whole || before != c->syntax->problems.error_count ||
                 f->calls_misread || (stage_of(f) == V_GPU && !hold_to_gpu(c));
    if (!f->invalid && f->package->role == ROLE_BUILT) {
        warn_unread(c);
    }
    f->checking = false;
    note_declaration(f, first);
    finish_body(checked, f);
}
void check_all(Checked *checked) {
    check_program(checked);
    lower(checked, checked->functions);
    reach_program(checked);
    for (Function *f = checked->functions; f; f = f->next) {
        finalize_mir(checked, f, checked->program->arena);
    }
    tell_differing(checked);
    lay_out_frames(checked);
    check_all_grants(checked->program);
}
