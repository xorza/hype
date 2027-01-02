#include "declare.h"
#include "base/arena.h"
#include "checker.h"
#include "effects.h"
#include "entry.h"
#include "generics.h"
#include "intrinsic.h"
#include "lang.h"
#include "made_functions.h"
#include "manifest/manifest.h"
#include "marker_kind.h"
#include "names.h"
#include "on_demand.h"
#include "record.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/notes.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/callable.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "shape.h"
#include "source/diagnostic.h"
#include "sources.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include "type_read.h"
#include <assert.h>
#include <string.h>

static size_t declare(Checker *c, Function *f);
bool c_pointer(Type type) {
    if (is_lang(type, LI_OPTION) && named_record(type)->generics.count == 1) {
        type = named_record(type)->generics.args[0].type;
    }
    return type.kind == EXTERN_FUNCTION || (pointer(type) && !unsized(*element_of(type)));
}
static bool c_type(Type type) {
    return numeric(type) || type.kind == BOOLEAN || c_pointer(type) ||
           (type.kind == STRUCT_TYPE && record_of(type)->c_layout);
}
bool c_field(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    return c_type(type);
}
bool external_type(Checker *c, const Node *at, Type type) {
    if (type.kind == UNKNOWN || c_type(type)) {
        return type.kind != UNKNOWN;
    }
    check_error(c, at,
                "an `extern` function takes and returns only numbers, `bool`, raw pointers, an "
                "`extern fn`, an `Option` of one and a `@layout(c)` struct");
    return false;
}
Checker signature_context(Checked *checked, Function *f) {
    Checker c = {.checked = checked,
                 .arena = checked->program->arena,
                 .module = f->module,
                 .syntax = f->module->syntax,
                 .generics = f->generics,
                 .function = f};
    c.turn = made_turns(&c, f);
    return c;
}
void function_bounds(Checker *c, Function *f) {
    const Node *n = f->node;
    const Tag outer = exposure_of_member(f);
    c->exposure = f->trait            ? tag_of(f->trait->item->node, R_VISIBILITY)
                  : n->kind == N_TEST ? V_PRIVATE
                                      : exposed_by(c->module, n, outer);
    if (f->generics.count == f->impl_count && child_if_any(n, R_GENERICS)) {
        const size_t before = c->syntax->problems.error_count;
        f->generics = parameters(c, f->generics, n);
        c->generics = f->generics;
        read_bounds(c, f->generics, f->impl_count);
        f->invalid_signature = before != c->syntax->problems.error_count;
    }
    if (!operation(f) && !f->effects.items && child(n, R_EFFECTS)) {
        const size_t before = c->syntax->problems.error_count;
        read_effects(c, f);
        f->invalid_signature = f->invalid_signature || before != c->syntax->problems.error_count;
    }
}
void signature(Checked *checked, Function *f) {
    if (is_brought(f->package) && f->index == SIZE_MAX && !f->trait && !f->origin) {
        enqueue(checked, f);
    }
    read_signature(checked, f);
}
Function *lang_function(Checked *checked, Lang lang) {
    const Item *item = checked->lang.items[lang];
    if (!item) {
        return NULL;
    }
    signature(checked, item->value.function);
    return item->value.function;
}
void read_signature(Checked *checked, Function *f) {
    if (f->qualified) {
        return;
    }
    Checker c = signature_context(checked, f);
    const size_t before = c.syntax->problems.error_count;
    const size_t first = c.syntax->problems.count;
    if (record_if_any(f->owner) && named_record(f->owner)->item) {
        const Item *item = named_record(f->owner)->item;
        (void)declared_type(&c, item);
    }
    const size_t named = declare(&c, f);
    f->invalid_signature =
        f->invalid_signature || before != c.syntax->problems.error_count || holds_unknown(f);
    f->invalid = f->invalid_signature;
    // A name says nothing of what the function takes and gives.
    for (size_t i = 0; i < named; ++i) {
        check_binding_name(c.syntax, &f->params[i]);
    }
    note_made(f, first);
}

static bool main_function(const Function *f) {
    return !strcmp(f->name, "main") && !strcmp(f->module->name, "main");
}
static void check_receiver(Checker *c, Function *f, const Node *param, size_t index) {
    const Binding *b = &f->params[index];
    if (!f->owner.name || strcmp(b->name, "self") != 0) {
        return;
    }
    const Type ty = without_reference(b->type);
    if (index ||
        (ty.kind != UNKNOWN && !same_type(ty, f->owner) && !same_type(b->type, f->owner))) {
        f->unread_signature = true;
        const char *message =
            "`self` is a method's first parameter, and a `Self`, a `&Self` or a `&mut Self`";
        diagnose(c->syntax, (Problem){.span = index ? b->at->span : span_of(required(param, R_TY)),
                                      .text = message});
    }
}
// Whether a program runs `f` with no call of it in the source.
static bool started_by_program(const Checked *checked, const Function *f) {
    bool started = main_function(f);
    for (Lang i = 0; i < LI_COUNT; ++i) {
        const Item *item = checked->lang.items[i];
        // A shader runs one that is so by its shape.
        started = started || (item && item->node == f->node &&
                              !(stage_of(f) == V_GPU && shape_head(lang_shape(i)).on_gpu));
    }
    return started;
}
static bool marked_for_caller(const Syntax *s, const Node *n) {
    for (const Node *a = child_if_any(n, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(s, a) == MARK_PANICS_AT_CALLER) {
            return true;
        }
    }
    return false;
}
// Whether the trait that `f`, of an impl, is of says so of it.
static bool trait_marks(const Function *f) {
    const Trait *trait = f->implementation ? f->implementation->header.trait : NULL;
    const Node *n =
        trait ? trait_item(trait, token_text(f->module->syntax, token_of(f->node, R_NAME))) : NULL;
    return n && n->kind == N_FN && marked_for_caller(trait->item->module->syntax, n);
}
static void caller_parameter(Checker *c, Function *f, const Token *at) {
    Binding *b = &f->params[f->arity];
    *b = (Binding){.at = at,
                   .name = "caller",
                   .function = f,
                   .type = reference_to(c->arena, SHARED_REF, primitive("Str")),
                   .slot = f->arity + 1};
    ++f->arity;
}
// Gives how many parameters it names, none where what is wrong leaves them unread.
static size_t declare(Checker *c, Function *f) {
    const Node *n = f->node;
    const Token *at = token_of(n, R_NAME);
    f->qualified = qualified_name(c->arena, c->checked, f->module, f->name);
    const bool variable = n->kind == N_EXTERN_LET;
    f->waits = !variable && tag_of(n, R_ASYNCNESS) == V_ASYNC;
    const bool external = c_function(f);
    const bool callback = external && child(n, R_BODY);
    const bool unsafe_fn = n->kind != N_TEST && tag_of(n, R_SAFETY) == V_UNSAFE;
    if ((variable || (external && !callback)) && !unsafe_fn) {
        const Token *keyword = n->first;
        while (keyword < at && keyword->kind != T_EXTERN) {
            ++keyword;
        }
        diagnose(c->syntax,
                 (Problem){.span = keyword->span,
                           .text = variable
                                       ? "a variable of a library is written `unsafe extern let`"
                                       : "an external function is written `unsafe extern fn`, "
                                         "and one that C calls has a body"});
    }
    const Tag stage = stage_of(f);
    if (stage != V_ANY && started_by_program(c->checked, f)) {
        diagnose(
            c->syntax,
            (Problem){.span = at->span,
                      .text = stage == V_GPU
                                  ? "a program runs this function, so it is no `gpu fn`"
                                  : "a program runs this function, so it is no `comptime fn`"});
    }
    if (variable) {
        check_unsafe(f->module, at->span);
        c->exposure = exposed_by(c->module, n, exposure_of_member(f));
        const Node *written = required(n, R_TY);
        Type ty = read_type(c, written);
        if (ty.kind != UNKNOWN && !c_field(ty)) {
            check_error(c, written,
                        "a variable of a library is a number, `bool`, a raw pointer to a type "
                        "with a size, an `extern fn`, an `Option` of one, an array of them or a "
                        "`@layout(c)` struct");
            ty = unknown_type();
        }
        const TypeKind kind = tag_of(n, R_MUTABILITY) == V_MUTABLE ? MUT_PTR : RAW_PTR;
        f->result = reference_to(c->arena, kind, ty);
        return 0;
    }
    const bool is_main = main_function(f);
    const bool test = n->kind == N_TEST;
    if (callback) {
        if (child(n, R_GENERICS)) {
            diagnose(c->syntax,
                     (Problem){.span = span_of(required(n, R_GENERICS)),
                               .text = "a function that C calls has no generic parameters: "
                                       "its address is that of one"});
        }
        if (token_of(n, R_LIBRARY)) {
            diagnose(c->syntax, (Problem){.span = span_of(required(n, R_BODY)),
                                          .text = "a function of a library has no body, and one of "
                                                  "the program that C calls names no library"});
        }
    }
    // No other passes the line of its caller on.
    const bool passes_caller = !f->waits && stage != V_GPU;
    bool intrinsic = false, instruction = false, known = true;
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        const MarkerKind kind = marker_kind(c->syntax, a);
        if (kind == MARK_INTRINSIC && takes_marker(kind, n, n)) {
            intrinsic = true;
        } else if (kind == MARK_INSTRUCTION) {
            instruction = true;
        } else if (kind == MARK_PANICS_AT_CALLER && takes_marker(kind, n, n) &&
                   !f->implementation) {
            f->panics_at_caller = passes_caller;
            if (!passes_caller) {
                misplaced_marker(c->syntax, a);
            }
        } else if (kind == MARK_UNKNOWN && !test) {
            // What it takes and gives is not known under a marker that is not.
            known = false;
        }
    }
    f->panics_at_caller = f->panics_at_caller || (passes_caller && trait_marks(f));
    if (unsafe_fn || stage == V_GPU || (external && !callback)) {
        check_unsafe(f->module, at->span);
    }
    if (is_main && child(n, R_GENERICS)) {
        name_error(c, at, "` takes no generic parameters");
        return 0;
    }
    if (variadic_function(f) && (!external || callback)) {
        diagnose(
            c->syntax,
            (Problem){.span = token_of(n, R_VARIADIC)->span,
                      .text = "only a function of a library takes more arguments, past `...`"});
    }
    f->missing_body = !external && !intrinsic && !instruction && !f->trait && !child(n, R_BODY);
    if (!known) {
        f->unread_signature = true;
        return 0;
    }
    function_bounds(c, f);
    f->result = test              ? primitive("u8")
                : child(n, R_RET) ? read_type(c, child(n, R_RET))
                                  : unit_type();
    const Node *params = child(n, R_PARAMS);
    f->arity = node_count(params);
    f->params = NEW(c->arena, Binding,
                    f->arity + effects_named(c->module, child(n, R_EFFECTS)) +
                        (f->panics_at_caller ? 1U : 0U));
    for (size_t i = 0; i < f->arity; i++, params = params->next) {
        const Token *token = token_of(params, R_NAME);
        Binding *b = &f->params[i];
        *b = (Binding){.name = token_text(c->syntax, token),
                       .at = token,
                       .function = f,
                       .type = read_type(c, required(params, R_TY)),
                       .mutable = tag_of(params, R_MUTABILITY) == V_MUTABLE,
                       .outer = i ? &f->params[i - 1] : NULL,
                       .previous = i ? &f->params[i - 1] : NULL,
                       .slot = i + 1};
        check_receiver(c, f, params, i);
        if (external) {
            (void)external_type(c, required(params, R_TY), b->type);
        }
        // The language's name is told of as one, and declares nothing.
        if (f->unread_signature || reserved_name(b->name)) {
            continue;
        }
        for (Binding *other = b->outer; other; other = other->outer) {
            if (!strcmp(b->name, other->name)) {
                redeclared(c->syntax, token, b->name, other->at);
                break;
            }
        }
    }
    if (operation(f)) {
        read_effects(c, f);
    }
    c->exposure = V_PRIVATE;
    const size_t written = f->unread_signature ? 0 : f->arity;
    if (intrinsic && !f->unread_signature) {
        check_intrinsic(f, c->checked->program->library[LIBRARY_CORE]);
    }
    if (external && f->result.kind != UNIT && f->result.kind != NEVER) {
        (void)external_type(c, child(n, R_RET), f->result);
    }
    if (test || (is_main && !external)) {
        check_entry(c, f, at);
    }
    effect_parameters(c, f);
    if (!external && !f->unread_signature && !(named_sources(c, f) && held_sources(c, f))) {
        f->unread_signature = true;
        f->result = unknown_type();
    }
    if (f->panics_at_caller) {
        caller_parameter(c, f, at);
    }
    return written;
}
