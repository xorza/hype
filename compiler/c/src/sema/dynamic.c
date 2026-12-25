#include "dynamic.h"
#include "condition.h"
#include "effects.h"
#include "instance.h"
#include <assert.h>
#include <string.h>

static const Type unknown = {.name = "?"};
struct ObjectType {
    Type type;
    Bound bound;
    ObjectType *next;
};

const Bound *dynamic_bound(Type object, const Trait *trait) {
    for (const Bound *b = object.dynamic; b; b = b->next) {
        if (b->trait == trait) {
            return b;
        }
    }
    return NULL;
}
Type object_type(Arena *arena, Bound bound) {
    Trait *trait = bound.trait;
    for (const ObjectType *p = trait->objects; p; p = p->next) {
        if (same_arguments(p->bound.args, bound.args)) {
            return p->type;
        }
    }
    ObjectType *p = NEW(arena, ObjectType, 1);
    bound.next = NULL;
    *p = (ObjectType){.bound = bound, .next = trait->objects};
    p->type = (Type){.kind = DYN_TYPE,
                     .name = combine(arena, "dyn ", bound_name(arena, &bound), ""),
                     .dynamic = &p->bound,
                     .nested = argument_types(bound.args)};
    trait->objects = p;
    Bound *tail = &p->bound;
    for (const Bound *s = trait->supers; s; s = s->next) {
        if (dynamic_bound(p->type, s->trait)) {
            continue;
        }
        tail->next = NEW(arena, Bound, 1);
        tail = tail->next;
        *tail =
            (Bound){.trait = s->trait, .args = substitute_arguments(arena, bound.args, s->args)};
    }
    return p->type;
}

static const char *unavailable(const Syntax *syntax, const Node *method) {
    const Node *first = child(method, R_PARAMS);
    if (child(method, R_GENERICS)) {
        return "` has parameters of its own";
    }
    if (!first || !equals(spelling(syntax, token_of(first, R_NAME)), "self")) {
        return "` takes no `self`";
    }
    const Node *ret = child(method, R_RET);
    const Node *last = first;
    while (last->next) {
        last = last->next;
    }
    for (const Token *t = first->last + 1; t <= (ret ? ret : last)->last; t++) {
        if (t->kind == T_IDENT && equals(spelling(syntax, t), "Self")) {
            return "` names `Self` past its `self`";
        }
    }
    for (const Node *use = child(method, R_USES); use; use = use->next) {
        if (tag_of(use, R_FORM) != V_DYN) {
            return "` uses an effect with no `dyn`, compiled for each";
        }
    }
    return NULL;
}

static bool allowed(Checker *c, const Node *at, Type object) {
    for (const Bound *b = object.dynamic; b; b = b->next) {
        const Item *item = b->trait->item;
        if (is_effect(b->trait)) {
            continue;
        }
        const Syntax *syntax = &item->module->syntax;
        for (const Node *method = child(item->node, R_ITEMS); method; method = method->next) {
            if (method->kind != N_FN) {
                continue;
            }
            const char *why = unavailable(syntax, method);
            if (!why) {
                continue;
            }
            const Token *name = token_of(method, R_NAME);
            const char *id =
                combine(c->arena, item->name, ".", copy_text(c->arena, spelling(syntax, name)));
            const char *qualified = qualified_name(c->arena, c->checked, item->module, id);
            const char *start = combine(c->arena, "`", object.name,
                                        "` calls its trait's functions through a table, and `");
            diagnose(c->syntax, (Problem){.span = span_of(at),
                                          .text = combine(c->arena, start, qualified, why),
                                          .note_file = &syntax->file,
                                          .note_span = name->span,
                                          .note = "declared here"});
            return false;
        }
    }
    return true;
}

Type dynamic_type(Checker *c, const Node *n) {
    const Node *ty = required(n, R_TY);
    const Node *base = ty->kind == N_BRACKET ? required(ty, R_BASE) : ty;
    const Item *item = path_item(c->module, base);
    if (!item || (item->node->kind != N_EFFECT && item->node->kind != N_TRAIT)) {
        check_error(c, base, "expected a trait or an effect");
        return unknown;
    }
    check_exposure(c->module, base->last, c->exposure, item);
    check_available(c->module, base->last, item->module, item->node);
    Trait *trait = item->value.trait;
    if (trait->exclusive) {
        no_reference(c, n, trait);
        return unknown;
    }
    Generics args = fresh_arguments(c->arena, trait->generics);
    if (!args.count) {
        return unknown;
    }
    args.args[0].type = unknown;
    const size_t count = node_count(child(ty, R_ARGS));
    if (count != args.count - 1) {
        wrong_generic_count(c, ty, item->name, args.count - 1, args.count - 1, count);
        return unknown;
    }
    if (!read_arguments(c, ty, item->name, args, 1, count)) {
        return unknown;
    }
    const Type type = object_type(c->arena, (Bound){.trait = trait, .args = args});
    return allowed(c, n, type) ? type : unknown;
}
static Bound concrete(Arena *arena, const Bound *bound, Type owner) {
    Generics args = fresh_arguments(arena, bound->args);
    args.args[0].type = owner;
    for (size_t i = 1; i < args.count; ++i) {
        args.args[i] = bound->args.args[i];
    }
    return (Bound){.trait = bound->trait, .args = args};
}
Expr *erase_reference(Checker *c, const Node *n, Type want, Expr *value) {
    Type object = *want.element;
    if (is_effect(object.dynamic->trait)) {
        check_error(c, n,
                    combine(c->arena, "a reference to an implementation of `",
                            object.dynamic->trait->item->name, "` is made by its name alone"));
        return make_expr(c, n, ERASE, unknown, value);
    }
    const Bound goal = concrete(c->arena, object.dynamic, *value->type.element);
    if (!check_requirement(c, n, &goal)) {
        return make_expr(c, n, ERASE, unknown, value);
    }
    return make_expr(c, n, ERASE, want, value);
}

static bool in_table(const Function *f) {
    const Node *self = child(f->node, R_PARAMS);
    if (!self || child(f->node, R_GENERICS)) {
        return false;
    }
    const Node *type = required(self, R_TY);
    return type->kind == N_UNARY &&
           (tag_of(type, R_OP) == V_REF || tag_of(type, R_OP) == V_REF_MUT);
}
size_t method_slot(const Function *callee) {
    if (!callee || !callee->trait || callee->owner.kind != DYN_TYPE) {
        return 0;
    }
    size_t slot = 1;
    for (const Bound *bound = callee->owner.dynamic; bound; bound = bound->next) {
        for (Function *f = bound->trait->methods; f; f = f->next_method) {
            if (!in_table(f)) {
                continue;
            }
            if (f == callee->origin) {
                return slot;
            }
            ++slot;
        }
    }
    return 0;
}

VTable *prepare_table(Checked *checked, Instruction *i) {
    const bool owning = i->at->kind == OWN;
    const Type object = owning ? i->at->type : *i->at->type.element;
    const Type owner = owning ? i->left.type : *i->left.type.element;
    if (owner.kind == DYN_TYPE) {
        assert(same_type(owner, object));
        i->kind = COPY;
        return NULL;
    }
    for (VTable *t = checked->tables; t; t = t->next) {
        if (same_type(t->object, object) && same_type(t->owner, owner)) {
            i->table = t;
            return t;
        }
    }
    size_t count = object.kind == FUNCTION_TYPE ? 2U : 1U;
    for (const Bound *b = object.dynamic; b; b = b->next) {
        for (const Function *f = b->trait->methods; f; f = f->next_method) {
            if (in_table(f)) {
                ++count;
            }
        }
    }
    Arena *arena = checked->program->arena;
    const size_t offset = align_up(checked->constants.length, 8);
    repeat(&checked->constants, 0, offset - checked->constants.length + count * 8);
    VTable *t = NEW(arena, VTable, 1);
    *t = (VTable){.object = object,
                  .owner = owner,
                  .count = count,
                  .offset = offset,
                  .next = checked->tables,
                  .methods = (Function **)NEW(arena, Function *, count)};
    t->methods[0] = NULL;
    i->table = checked->tables = t;
    if (object.kind == FUNCTION_TYPE) {
        assert(owner.record && owner.record->closure);
        t->methods[1] = function_instance(arena, owner.record->closure, owner.record->generics);
        return t;
    }
    size_t slot = 1;
    for (const Bound *b = object.dynamic; b; b = b->next) {
        Bound bound = concrete(arena, b, owner);
        for (Function *f = b->trait->methods; f; f = f->next_method) {
            if (!in_table(f)) {
                continue;
            }
            signature(checked, f);
            if (f->generics.count != bound.args.count || !f->result.name) {
                t->methods[slot++] = NULL;
                continue;
            }
            Function *instance = function_instance(arena, f, bound.args);
            t->methods[slot++] = resolve_method(arena, instance);
        }
    }
    assert(slot == t->count);
    return t;
}
