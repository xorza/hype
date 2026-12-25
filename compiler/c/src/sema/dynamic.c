#include "dynamic.h"
#include "base/bytes.h"
#include "callable.h"
#include "condition.h"
#include "effects.h"
#include "inference.h"
#include "instance.h"
#include "regions.h"
#include <assert.h>
#include <stdlib.h>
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
                     .nested = argument_types(bound.args),
                     .variable = open_argument(bound.args)};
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

Type dynamic_type(Checker *c, const Node *n, TypeKind outer) {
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
    const ThreadMarks marks = thread_marks(c, n);
    if (is_effect(trait)) {
        if (outer != SHARED_REF) {
            check_error(
                c, n,
                combine(c->arena, "`", type.name,
                        "` stands behind a `&`, as what is in force for an effect is lent"));
            return unknown;
        }
        if (marks) {
            check_error(c, n,
                        combine(c->arena, "`", type.name, "` is `Send` and `Sync` with no mark"));
            return unknown;
        }
    }
    return allowed(c, n, type) ? thread_type(c->arena, type, marks) : unknown;
}
static Bound concrete(Arena *arena, const Bound *bound, Type owner) {
    Generics args = fresh_arguments(arena, bound->args);
    args.args[0].type = owner;
    for (size_t i = 1; i < args.count; ++i) {
        args.args[i] = bound->args.args[i];
    }
    return (Bound){.trait = bound->trait, .args = args};
}
bool check_erasure(Checker *c, const Node *n, Type target, Type owner) {
    const Bound goal = concrete(c->arena, target.dynamic, owner);
    return check_requirement(c, n, &goal) && check_threads(c, n, owner, target.threads);
}
Expr *erase_reference(Checker *c, const Node *n, Type want, Expr *value) {
    Type object = *want.element;
    assert(!is_effect(object.dynamic->trait));
    if (!want.variable && !value->type.variable &&
        !check_erasure(c, n, object, *value->type.element)) {
        c->function->invalid = true;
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
    size_t slot = TABLE_METHODS;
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

size_t first_method(const Checked *checked) {
    return checked->drop_in_place ? TABLE_DROP : TABLE_METHODS;
}
static size_t table_count(Type object) {
    size_t count = TABLE_METHODS + (object.kind == FUNCTION_TYPE ? 1U : 0U);
    for (const Bound *b = object.dynamic; b; b = b->next) {
        for (const Function *f = b->trait->methods; f; f = f->next_method) {
            if (in_table(f)) {
                ++count;
            }
        }
    }
    return count;
}
Layout table_layout(Type object) {
    size_t words = table_count(object);
    for (const Bound *b = object.dynamic; b && b->next; b = b->next) {
        words++;
    }
    return (Layout){words * 8, 8};
}
static VTable *find_table(const Checked *checked, Type object, Type owner) {
    for (VTable *t = checked->tables; t; t = t->next) {
        if (same_type(t->object, object) && same_type(t->owner, owner)) {
            return t;
        }
    }
    return NULL;
}
static VTable *table_for(Checked *checked, Type object, Type owner) {
    VTable *known = find_table(checked, object, owner);
    if (known) {
        return known;
    }
    const size_t count = table_count(object);
    const Layout table = table_layout(object);
    Arena *arena = checked->program->arena;
    const size_t offset = align_up(checked->constants.length, table.alignment);
    repeat(&checked->constants, 0, offset - checked->constants.length + table.size);
    VTable *t = NEW(arena, VTable, 1);
    *t = (VTable){.object = object,
                  .owner = owner,
                  .count = count,
                  .offset = offset,
                  .next = checked->tables,
                  .methods = (Function **)NEW(arena, Function *, count)};
    const Layout layout = layout_of(owner);
    unsigned char *data = (unsigned char *)checked->constants.data + offset;
    write_bits(data + (size_t)TABLE_SIZE * 8, 8, layout.size);
    write_bits(data + (size_t)TABLE_ALIGNMENT * 8, 8, layout.alignment);
    t->methods[TABLE_DROP] = NULL;
    if (checked->drop_in_place) {
        Generics g = fresh_arguments(arena, checked->drop_in_place->generics);
        g.args[0].type = owner;
        t->methods[TABLE_DROP] = function_instance(arena, checked->drop_in_place, g);
    }
    checked->tables = t;
    if (object.kind == FUNCTION_TYPE) {
        assert(owner.record && owner.record->closure);
        t->methods[TABLE_METHODS] =
            function_instance(arena, owner.record->closure, owner.record->generics);
        return t;
    }
    size_t slot = TABLE_METHODS;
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

VTable *prepare_table(Checked *checked, const Function *caller, Instruction *i) {
    const bool owning = i->at->kind == OWN;
    Type object = owning ? i->at->type : *i->at->type.element;
    Type owner = owning ? i->left.type : *i->left.type.element;
    // The thread bounds restrict which values may be erased, not the methods they call.
    object.threads = LOCAL_ONLY;
    if (owner.kind == DYN_TYPE) {
        owner.threads = LOCAL_ONLY;
        if (same_type(owner, object)) {
            i->kind = COPY;
            return NULL;
        }
        size_t slot = table_count(owner);
        for (const Bound *b = owner.dynamic->next; b; b = b->next, slot++) {
            if (b->trait == object.dynamic->trait) {
                i->kind = UPCAST_TYPE;
                i->constant = slot * 8;
                return NULL;
            }
        }
        if (caller->module->syntax.error_count) {
            return NULL;
        }
        abort();
    }
    Arena *arena = checked->program->arena;
    const VTable *old = checked->tables;
    VTable *table = table_for(checked, object, owner);
    i->table = table;
    if (old == checked->tables || !object.dynamic) {
        return table;
    }
    // Each bound already includes its transitive supertraits. Reserve all their tables
    // before writing relative offsets so a diamond shares the table of its base.
    for (const Bound *b = object.dynamic->next; b; b = b->next) {
        (void)table_for(checked, object_type(arena, *b), owner);
    }
    for (const VTable *t = checked->tables; t != old; t = t->next) {
        size_t slot = t->count;
        for (const Bound *b = t->object.dynamic->next; b; b = b->next, slot++) {
            const VTable *sup = find_table(checked, object_type(arena, *b), owner);
            if (!sup) {
                abort();
            }
            unsigned char *data = (unsigned char *)checked->constants.data + t->offset;
            write_bits(data + slot * 8, 8, sup->offset - t->offset);
        }
    }
    return table;
}
Type boxed_type(Type box) {
    if (!is_lang(box, LI_BOX) || box.record->count != 2 ||
        box.record->members[0].type.kind != MUT_PTR) {
        return unknown;
    }
    return *box.record->members[0].type.element;
}
static bool weaker(Type target, Type source) {
    return target.threads == LOCAL_ONLY || source.threads == BOTH_MARKS ||
           target.threads == source.threads;
}
bool may_upcast(Type target, Type source) {
    if (source.kind != DYN_TYPE || target.kind != DYN_TYPE) {
        return false;
    }
    const Bound *sup = dynamic_bound(source, target.dynamic->trait);
    return sup && same_arguments(sup->args, target.dynamic->args);
}
// A function taking a fresh reference on every call can also accept a fixed one.
// Every reference it gives, and every one it may keep, must still be permitted.
static bool accepts_regions(const Function *given, const Function *target) {
    const size_t results = region_count(target->result);
    for (size_t i = 0; i < given->given_count; ++i) {
        if (!given_region(target, given->given[i])) {
            return false;
        }
    }
    for (size_t i = 0; i < target->given_count && target->given[i] < results; ++i) {
        if (!given_region(given, target->given[i])) {
            return false;
        }
    }
    Function fitted = *given;
    fitted.given_count = target->given_count;
    fitted.given = target->given;
    return same_signature(&fitted, target);
}
Expr *fit_dynamic(Checker *c, const Node *n, Type want, Expr *value) {
    const Type from = value->type;
    Type given = from, target = want;
    const bool box = is_lang(want, LI_BOX);
    if (box) {
        given = boxed_type(from);
        target = boxed_type(want);
        if (!unsized(target) || given.kind == UNKNOWN ||
            !same_type(want.record->members[1].type, from.record->members[1].type)) {
            return value;
        }
    } else if (reference(want) && want.kind == from.kind) {
        given = *from.element;
        target = *want.element;
    }
    if (given.kind == target.kind && (given.kind == DYN_TYPE || given.kind == FUNCTION_TYPE)) {
        if (!weaker(target, given)) {
            if (target.kind == DYN_TYPE && target.dynamic->trait != given.dynamic->trait &&
                may_upcast(target, given)) {
                (void)check_threads(c, n, given, target.threads);
                return make_expr(c, n, UNMARK, want, value);
            }
            return value;
        }
        if (target.kind == FUNCTION_TYPE &&
            given.signature->given_count < target.signature->given_count &&
            accepts_regions(given.signature, target.signature)) {
            return make_expr(c, n, UNMARK, want, value);
        }
        if (target.threads != given.threads) {
            given.threads = target.threads;
            if (same_type(given, target)) {
                return make_expr(c, n, UNMARK, want, value);
            }
        }
        if (target.kind == DYN_TYPE && given.dynamic != target.dynamic &&
            dynamic_bound(given, target.dynamic->trait)) {
            if (!may_upcast(target, given)) {
                (void)check_erasure(c, n, target, given);
                return make_expr(c, n, ERASE, unknown, value);
            }
            return make_expr(c, n, ERASE, want, value);
        }
    }
    if (!box) {
        return value;
    }
    if (target.kind == SLICE_TYPE && given.kind == ARRAY_TYPE && can_unsize(target, given)) {
        return make_expr(c, n, UNSIZE, want, value);
    }
    if (target.kind == DYN_TYPE && given.kind != DYN_TYPE && !unsized(given)) {
        if (!check_erasure(c, n, target, given)) {
            c->function->invalid = true;
        }
        return make_expr(c, n, ERASE, want, value);
    }
    if (target.kind == FUNCTION_TYPE && given.record && given.record->closure) {
        (void)closure_as(c, n, given, target, SHARED_REF);
        return make_expr(c, n, ERASE, want, value);
    }
    return value;
}
