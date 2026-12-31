#include "dynamic.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "base/intern.h"
#include "instance.h"
#include "layout.h"
#include "method.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/on_demand.h"
#include "solve.h"
#include "source/text.h"
#include "stated.h"
#include "syntax/node.h"
#include "type.h"
#include "unify.h"
#include <assert.h>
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
bool has_supertrait(Type object, const Trait *trait) {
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
bool lends_self(const Node *self) {
    const Node *type = required(self, R_TY);
    return type->kind == N_UNARY &&
           (tag_of(type, R_OP) == V_REF || tag_of(type, R_OP) == V_REF_MUT);
}
static Bound concrete(Arena *arena, const Bound *bound, Type owner) {
    Bound goal = goal_for(arena, bound->trait, owner);
    for (size_t i = 1; i < goal.args.count; ++i) {
        goal.args.args[i] = bound->args.args[i];
    }
    return goal;
}
// What `object` asks of `owner`, which is behind it.
Bound asked_behind(Arena *arena, Type object, Type owner) {
    const Bound *bound = object_bound(object);
    Bound need = concrete(arena, bound, owner);
    const size_t own = need.args.count;
    need.stated = (Generics){.params = bound->args.params + own,
                             .args = bound->args.args + own,
                             .count = bound->args.count - own};
    return need;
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
size_t table_count(Type object) {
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
VTable *find_table(const Checked *checked, Type object, Type owner) {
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
VTable *table_for(Checked *checked, Type object, Type owner) {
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
bool weaker(Type target, Type source) {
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
