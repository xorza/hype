#include "dynamic.h"
#include "checker.h"
#include "on_demand.h"
#include "path.h"
#include "requirements.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/dynamic.h"
#include "sema/types/method.h"
#include "sema/types/solve.h"
#include "sema/types/stated.h"
#include "sema/types/unify.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "stated_types.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include <assert.h>

static const char *unavailable(const Module *module, const Node *method) {
    const Syntax *syntax = module->syntax;
    const Node *first = child(method, R_PARAMS);
    const bool has_self = first && equals(spelling(syntax, token_of(first, R_NAME)), "self");
    // One that takes `self` by value has no slot, so nothing else of it is asked.
    if (has_self && !lends_self(first)) {
        return NULL;
    }
    if (tag_of(method, R_ASYNCNESS) == V_ASYNC) {
        return "` is `async`, and each implementation needs room of its own size to run";
    }
    if (child(method, R_GENERICS)) {
        return "` has parameters of its own";
    }
    for (const Node *use = child(method, R_EFFECTS); use; use = use->next) {
        // One that is no effect is told of where it is written.
        const Item *effect = read_module_path(module, required(use, R_EFFECT)).item;
        if (tag_of(use, R_FORM) != V_DYN && effect &&
            (effect->node->kind == N_EFFECT || effect->node->kind == N_EFFECT_SET)) {
            return "` uses an effect with no `dyn`, compiled for each";
        }
    }
    if (!has_self) {
        return "` takes no `self`";
    }
    const Node *ret = child(method, R_RET);
    const Node *last = first;
    while (last->next) {
        last = last->next;
    }
    for (const Token *t = first->last + 1; t <= (ret ? ret : last)->last; t++) {
        // The object states what an associated type of it is.
        if (t->kind == T_IDENT && equals(spelling(syntax, t), "Self") && t[1].kind != T_DOT) {
            return "` names `Self` past its `self`";
        }
    }
    return NULL;
}

// Whether a trait states a bound by a trait that is given its `Self`, beside the type it bounds.
static bool gives_self(const Trait *trait) {
    const Parameter *self = trait->generics.params[0];
    for (size_t i = 0; i < trait->generics.count; ++i) {
        for (const Bound *b = i ? trait->generics.params[i]->bounds : trait->supers; b;
             b = b->next) {
            for (size_t j = i ? 0 : 1; !b->inherited && j < b->args.count; ++j) {
                if (mentions_parameter(b->args.args[j].type, self)) {
                    return true;
                }
            }
            for (size_t j = 0; !b->inherited && j < b->stated.count; ++j) {
                if (mentions_parameter(b->stated.args[j].type, self)) {
                    return true;
                }
            }
        }
    }
    return false;
}

typedef struct {
    const Item *owner;
    const Token *name;
    const char *text;
} Refusal;

// Why there is no `dyn` by the trait, which `of` is one of: with no type for the object, it is of
// one that states every associated type.
static Refusal refusal(Checker *c, const Trait *trait, Type object, const char *of) {
    const Item *item = trait->item;
    const Syntax *syntax = item->module->syntax;
    if (is_effect(trait)) {
        return (Refusal){0};
    }
    const char *table =
        combine(c->arena, of, " calls its trait's functions through a table, and `", "");
    if (gives_self(trait)) {
        const char *id = qualified_name(c->arena, c->checked, item->module, item->name);
        return (Refusal){
            .owner = item,
            .name = token_of(item->node, R_NAME),
            .text = combine(c->arena, table, id, "` asks a trait that is given its `Self`")};
    }
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        // Any other item in a trait is an error of its own, and an `impl` has no name.
        if (n->kind != N_FN && n->kind != N_ASSOC_TYPE) {
            continue;
        }
        const Token *name = token_of(n, R_NAME);
        const char *id = token_text(syntax, name);
        if (trait_item(trait, id) != n) {
            // The first of a name is the item.
            continue;
        }
        if (n->kind == N_ASSOC_TYPE) {
            if (object.kind == UNKNOWN || stated_type(object, n).kind != UNKNOWN) {
                continue;
            }
            const char *text = combine(c->arena, of, " does not say what its `", id);
            return (Refusal){
                .owner = item, .name = name, .text = combine(c->arena, text, "` is", "")};
        }
        Function *f = method_of(trait, id);
        if (f) {
            signature(c->checked, f);
        }
        if (f && has_receiver(f) && (f->unread_signature || holds_error(f->params[0].type, 0))) {
            // What is wrong with its `self` is told where it is declared.
            continue;
        }
        const char *why = unavailable(item->module, n);
        if (why) {
            const char *qualified = qualified_name(c->arena, c->checked, item->module,
                                                   combine(c->arena, item->name, ".", id));
            return (Refusal){
                .owner = item, .name = name, .text = combine(c->arena, table, qualified, why)};
        }
    }
    return (Refusal){0};
}

bool has_dyn(Checker *c, const Trait *trait) {
    bool has = !refusal(c, trait, unknown_type(), "").text;
    for (const Bound *s = trait->supers; s && has; s = s->next) {
        has = !refusal(c, s->trait, unknown_type(), "").text;
    }
    return has;
}

// Whether the trait of `object` has one, which is told of where not.
static bool check_declared(Checker *c, const Node *at, Type object) {
    const char *of = combine(c->arena, "`dyn ", object_bound(object)->trait->item->name, "`");
    for (const Bound *b = object_bound(object); b; b = b->next) {
        const Refusal found = refusal(c, b->trait, object, of);
        if (found.text) {
            diagnose(c->syntax, (Problem){.span = span_of(at),
                                          .text = found.text,
                                          .note_file = &found.owner->module->syntax->file,
                                          .note_span = found.name->span,
                                          .note = "declared here"});
            return false;
        }
    }
    return true;
}

Type dynamic_type(Checker *c, const Node *n, TypeKind outer) {
    ThreadMarks marks = LOCAL_ONLY;
    const bool valid = thread_marks(c, n, &marks);
    const Node *ty = required(n, R_TY);
    Bound bound = read_bound(c, unknown_type(), ty, BEHIND_DYN);
    Trait *trait = bound.trait;
    if (!trait || !valid) {
        return unknown_type();
    }
    const Type type = object_type(c->arena, behind_object(c->arena, &bound));
    if (is_effect(trait)) {
        if (outer != SHARED_REF) {
            check_error(
                c, n,
                combine(c->arena, "`", type.name,
                        "` stands behind a `&`, as what is in force for an effect is lent"));
            return unknown_type();
        }
        if (marks) {
            check_error(c, n,
                        combine(c->arena, "`", type.name, "` is `Send` and `Sync` with no mark"));
            return unknown_type();
        }
    }
    if (check_declared(c, n, type)) {
        hold_stated(c, ty, type);
    }
    return thread_type(c->arena, type, marks);
}

bool check_erasure(Checker *c, const Node *n, Type target, Type owner) {
    const Bound need = asked_behind(c->arena, target, owner);
    Bound goal = need;
    goal.stated = (Generics){0};
    if (!check_requirement(c, n, &goal)) {
        return false;
    }
    const StatedOther other = stated_other(c->arena, &need);
    if (other.name) {
        diagnose(c->syntax, stating_other(c, (Problem){.span = span_of(n)}, &other));
        return false;
    }
    return check_threads(c, n, owner, target.threads);
}

Expr *erase_reference(Checker *c, const Node *n, Type want, Expr *value) {
    Type object = *element_of(want);
    assert(!is_effect(object_bound(object)->trait));
    if (want.open || value->type.open) {
        // What the `dyn` states and what the value gives say each of the other.
        const Bound need = asked_behind(c->arena, object, *element_of(value->type));
        (void)stated_other(c->arena, &need);
        want = resolve_type(c->arena, want);
        value->type = resolve_type(c->arena, value->type);
        object = *element_of(want);
    }
    if (!want.open && !value->type.open && !check_erasure(c, n, object, *element_of(value->type))) {
        c->function->invalid = true;
        return wrong_expr(c, n, value);
    }
    return make_expr(c, n, ERASE, want, value);
}
