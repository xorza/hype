#include "dynamic.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "base/intern.h"
#include "callable.h"
#include "instance.h"
#include "layout.h"
#include "sema/check/array.h"
#include "sema/check/closure.h"
#include "sema/check/dispatch.h"
#include "sema/check/effects.h"
#include "sema/check/expr.h"
#include "sema/check/inference.h"
#include "sema/check/methods.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/declare.h"
#include "sema/resolve/path.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/stated_types.h"
#include "sema/resolve/traits.h"
#include "solve.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

struct ObjectType {
    Type type;
    Bound bound;
    ObjectType *next;
};

static bool same_after_self(Generics a, Generics b) {
    for (size_t i = 1; i < a.count; ++i) {
        if (!same_argument(a.args[i], b.args[i])) {
            return false;
        }
    }
    return true;
}
const Bound *object_supertrait(Type object, const Bound *wanted) {
    for (const Bound *b = bound_if_any(object); b; b = b->next) {
        if (b->trait == wanted->trait && same_after_self(own_arguments(b), own_arguments(wanted))) {
            return b;
        }
    }
    return NULL;
}
static bool has_supertrait(Type object, const Trait *trait) {
    for (const Bound *b = bound_if_any(object); b; b = b->next) {
        if (b->trait == trait) {
            return true;
        }
    }
    return false;
}
static void add_supertraits(Arena *arena, ObjectType *object) {
    object->bound.next = NULL;
    Bound *tail = &object->bound;
    for (const Bound *s = object->bound.trait->supers; s; s = s->next) {
        const Bound asked = asked_by(arena, s, object->bound.args);
        Bound sup = behind_object(arena, &asked);
        inherit_stated(arena, &sup, &object->bound);
        if (!object_supertrait(object->type, &sup)) {
            tail->next = NEW(arena, Bound, 1);
            tail = tail->next;
            *tail = sup;
        }
    }
}
void settle_objects(Arena *arena, const Trait *trait) {
    for (ObjectType *p = trait->objects; p; p = p->next) {
        add_supertraits(arena, p);
    }
}
Type object_type(Arena *arena, Bound bound) {
    Trait *trait = bound.trait;
    for (const ObjectType *p = trait->objects; p; p = p->next) {
        if (same_arguments(p->bound.args, bound.args) && same_stated(p->bound.args, bound.args)) {
            return p->type;
        }
    }
    ObjectType *p = NEW(arena, ObjectType, 1);
    *p = (ObjectType){.bound = bound, .next = trait->objects};
    p->type = (Type){.kind = DYN_TYPE,
                     .name = combine(arena, "dyn ", bound_name(arena, &bound), ""),
                     .data.dynamic = &p->bound,
                     .nested = argument_types(bound.args),
                     .open = open_arguments(bound.args)};
    trait->objects = p;
    add_supertraits(arena, p);
    return p->type;
}

// Whether `self` is a reference, by which a value that is behind a `dyn` is reached.
static bool lends_self(const Node *self) {
    const Node *type = required(self, R_TY);
    return type->kind == N_UNARY &&
           (tag_of(type, R_OP) == V_REF || tag_of(type, R_OP) == V_REF_MUT);
}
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
static Bound concrete(Arena *arena, const Bound *bound, Type owner) {
    Bound goal = goal_for(arena, bound->trait, owner);
    for (size_t i = 1; i < goal.args.count; ++i) {
        goal.args.args[i] = bound->args.args[i];
    }
    return goal;
}
// What `object` asks of `owner`, which is behind it.
static Bound asked_behind(Arena *arena, Type object, Type owner) {
    const Bound *bound = object_bound(object);
    Bound need = concrete(arena, bound, owner);
    const size_t own = need.args.count;
    need.stated = (Generics){.params = bound->args.params + own,
                             .args = bound->args.args + own,
                             .count = bound->args.count - own};
    return need;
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
        return make_expr(c, n, ERASE, unknown_type(), value);
    }
    return make_expr(c, n, ERASE, want, value);
}

static bool in_table(const Function *f) {
    const Node *self = child(f->node, R_PARAMS);
    return self && !child(f->node, R_GENERICS) && lends_self(self);
}
size_t method_slot(const Function *callee) {
    if (!callee || !callee->trait || callee->owner.kind != DYN_TYPE) {
        return 0;
    }
    const Bound *held = object_supertrait(
        callee->owner, &(Bound){.trait = callee->trait, .args = callee->generics});
    size_t slot = TABLE_METHODS;
    for (const Bound *bound = bound_if_any(callee->owner); bound; bound = bound->next) {
        for (Function *f = bound->trait->methods; f; f = f->next_method) {
            if (!in_table(f)) {
                continue;
            }
            if (bound == held && f == callee->origin) {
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
    for (const Bound *b = bound_if_any(object); b; b = b->next) {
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
    for (const Bound *b = bound_if_any(object); b && b->next; b = b->next) {
        words++;
    }
    return laid_out(words * 8, 8);
}
static uint64_t table_hash(Type object, Type owner) {
    return hashed(type_hash(object), type_hash(owner));
}
static bool table_has(const void *table, const void *key) {
    const VTable *const made = table, *const asked = key;
    return same_type(made->object, asked->object) && same_type(made->owner, asked->owner);
}
static VTable *find_table(const Checked *checked, Type object, Type owner) {
    const VTable asked = {.object = object, .owner = owner};
    return interned(&checked->tables_of, table_hash(object, owner), table_has, &asked);
}
static bool at_offset(const void *table, const void *key) {
    const VTable *t = table;
    return t->offset == *(const uint64_t *)key;
}
const VTable *table_at(const Checked *checked, uint64_t offset) {
    return interned(&checked->tables_at, hashed(0, offset), at_offset, &offset);
}
void set_table_layout(Checked *checked, const VTable *table) {
    const Layout layout = layout_of(table->owner);
    unsigned char *data = (unsigned char *)checked->constants.data + table->offset;
    write_bits(data + (size_t)TABLE_SIZE * 8, 8, layout.size);
    write_bits(data + (size_t)TABLE_ALIGNMENT * 8, 8, layout.alignment);
    if (is_closure(table->owner)) {
        write_bits(data + (size_t)TABLE_ROOM * 8, 8, record_of(table->owner)->run_offset);
    }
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
    memset((void *)t->methods, 0, count * sizeof(*t->methods));
    set_table_layout(checked, t);
    if (checked->drop_in_place) {
        Generics g = fresh_arguments(arena, checked->drop_in_place->generics);
        g.args[0].type = owner;
        t->methods[TABLE_DROP] = function_instance(arena, checked->drop_in_place, g);
    }
    checked->tables = t;
    intern(arena, &checked->tables_of, table_hash(object, owner), t);
    intern(arena, &checked->tables_at, hashed(0, offset), t);
    if (object.kind == FUNCTION_TYPE) {
        assert(is_closure(owner));
        t->methods[TABLE_METHODS] =
            function_instance(arena, named_record(owner)->closure, named_record(owner)->generics);
        return t;
    }
    size_t slot = TABLE_METHODS;
    for (const Bound *b = bound_if_any(object); b; b = b->next) {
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
    Type object = owning ? i->at->type : *element_of(i->at->type);
    Type owner = owning ? i->args[0].type : *element_of(i->args[0].type);
    // The thread bounds restrict which values may be erased, not the methods they call.
    object.threads = LOCAL_ONLY;
    if (owner.kind == DYN_TYPE) {
        owner.threads = LOCAL_ONLY;
        if (same_type(owner, object)) {
            i->kind = COPY;
            return NULL;
        }
        size_t slot = table_count(owner);
        const Bound *sup = object_supertrait(owner, object_bound(object));
        for (const Bound *b = object_bound(owner)->next; b; b = b->next, slot++) {
            if (b == sup) {
                i->kind = UPCAST_TYPE;
                i->data.constant = slot * 8;
                return NULL;
            }
        }
        if (caller->module->syntax->error_count) {
            return NULL;
        }
        abort();
    }
    Arena *arena = checked->program->arena;
    const VTable *old = checked->tables;
    VTable *table = table_for(checked, object, owner);
    i->data.table = table;
    if (old == checked->tables || !bound_if_any(object)) {
        return table;
    }
    // Each bound already includes its transitive supertraits. Reserve all their tables
    // before writing relative offsets so a diamond shares the table of its base.
    for (const Bound *b = object_bound(object)->next; b; b = b->next) {
        (void)table_for(checked, object_type(arena, *b), owner);
    }
    for (const VTable *t = checked->tables; t != old; t = t->next) {
        size_t slot = t->count;
        for (const Bound *b = object_bound(t->object)->next; b; b = b->next, slot++) {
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
static bool whole_box(Type box) {
    return is_lang(box, LI_BOX) && record_of(box)->count == 2 &&
           record_of(box)->members[0].type.kind == MUT_PTR;
}
Type boxed_type(Type box) {
    return whole_box(box) ? *element_of(record_of(box)->members[0].type) : unknown_type();
}
Type box_allocator(Type box) {
    return whole_box(box) ? record_of(box)->members[1].type : unknown_type();
}
static bool weaker(Type target, Type source) {
    return target.threads == LOCAL_ONLY || source.threads == BOTH_MARKS ||
           target.threads == source.threads;
}
bool may_upcast(Type target, Type source) {
    if (source.kind != DYN_TYPE || target.kind != DYN_TYPE) {
        return false;
    }
    const Bound *to = object_bound(target), *held = object_supertrait(source, to);
    return held && same_stated(held->args, to->args) && same_arguments(held->args, to->args);
}
Expr *fit_dynamic(Checker *c, const Node *n, Type want, Expr *value) {
    const Type from = value->type;
    Type given = from, target = want;
    const bool box = is_lang(want, LI_BOX);
    if (box) {
        given = boxed_type(from);
        target = boxed_type(want);
        if (!unsized(target) || given.kind == UNKNOWN ||
            !equate(c->arena, box_allocator(want), box_allocator(from))) {
            return value;
        }
    } else if (reference(want) && want.kind == from.kind) {
        given = *element_of(from);
        target = *element_of(want);
    }
    if (given.kind == target.kind && (given.kind == DYN_TYPE || given.kind == FUNCTION_TYPE)) {
        if (!weaker(target, given)) {
            if (target.kind == DYN_TYPE &&
                object_bound(target)->trait != object_bound(given)->trait &&
                may_upcast(target, given)) {
                if (!check_threads(c, n, given, target.threads)) {
                    c->function->invalid = true;
                }
                return make_expr(c, n, ERASE, want, value);
            }
            return value;
        }
        if (target.kind == FUNCTION_TYPE &&
            signature_of(given)->given_count < signature_of(target)->given_count &&
            accepts_regions(signature_of(given), signature_of(target))) {
            return make_expr(c, n, UNMARK, want, value);
        }
        if (target.threads != given.threads) {
            given.threads = target.threads;
            if (same_type(given, target)) {
                return make_expr(c, n, UNMARK, want, value);
            }
        }
        if (target.kind == DYN_TYPE && bound_if_any(given) != bound_if_any(target) &&
            object_bound(given)->trait != object_bound(target)->trait &&
            has_supertrait(given, object_bound(target)->trait)) {
            if (target.open) {
                const Bound need = asked_behind(c->arena, target, given);
                (void)stated_other(c->arena, &need);
                want = resolve_type(c->arena, want);
                target = box ? boxed_type(want) : *element_of(want);
            }
            if (!target.open && !may_upcast(target, given)) {
                (void)check_erasure(c, n, target, given);
                return make_expr(c, n, ERASE, unknown_type(), value);
            }
            return make_expr(c, n, ERASE, want, value);
        }
    }
    if (!box) {
        return value;
    }
    if (target.kind == SLICE_TYPE && given.kind == ARRAY_TYPE &&
        can_unsize(c->arena, target, given)) {
        return make_expr(c, n, UNSIZE, want, value);
    }
    if (target.kind == DYN_TYPE && given.kind != DYN_TYPE && !unsized(given)) {
        if (!target.open && !given.open && !check_erasure(c, n, target, given)) {
            c->function->invalid = true;
        }
        return make_expr(c, n, ERASE, want, value);
    }
    if (target.kind == FUNCTION_TYPE && is_closure(given)) {
        (void)closure_as(c, n, given, target, SHARED_REF);
        return make_expr(c, n, ERASE, want, value);
    }
    return value;
}
