#include "traits.h"
#include "base/arena.h"
#include "checker.h"
#include "context.h"
#include "generics.h"
#include "marker_kind.h"
#include "path.h"
#include "scope.h"
#include "sema/check/effects.h"
#include "sema/check/expr.h"
#include "sema/check/methods.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/associated.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "stated_types.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type_name.h"
#include "type_read.h"
#include <assert.h>
#include <string.h>

Bound goal_for(Arena *arena, Trait *trait, Type owner) {
    Generics args = fresh_arguments(arena, trait->generics);
    args.args[0].type = owner;
    return (Bound){.trait = trait, .args = args};
}
static const char *name_at(Checker *c, const Token *at) {
    return token_text(c->syntax, at);
}
Trait *declare_trait(Arena *arena, const Item *item, Lang kind) {
    Trait *trait = NEW(arena, Trait, 1);
    *trait = (Trait){.item = item, .lang = kind, .impl_tail = &trait->impls};
    return trait;
}
void define_trait(Checker *c, Item *item) {
    Trait *trait = item->value.trait;
    trait->checked = c->checked;
    const Node *n = item->node;
    if (n->kind == N_EFFECT) {
        trait->order = c->checked->effect_count++;
    }
    Parameter *self = NEW(c->arena, Parameter, 1);
    *self = (Parameter){.name = "Self", .node = n};
    for (const Node *attr = child(n, R_ATTRIBUTES); attr; attr = attr->next) {
        const MarkerKind kind = marker_kind(c->syntax, attr);
        if (n->kind == N_TRAIT && kind == MARK_UNSIZED) {
            self->unsized = true;
        } else if (n->kind == N_TRAIT && kind == MARK_MUST_CLOSE) {
            self->must_close = true;
        }
    }
    Generics outer = {.params = (Parameter **)NEW(c->arena, Parameter *, 1),
                      .args = NEW(c->arena, Argument, 1),
                      .count = 1};
    outer.params[0] = self;
    outer.args[0] =
        (Argument){.type = {.kind = TYPE_PARAM, .name = "Self", .data.parameter = self}};
    trait->generics = parameters(c, outer, n);
    self->bounds = NEW(c->arena, Bound, 1);
    *self->bounds = (Bound){.trait = trait, .args = trait->generics, .at = n, .module = c->module};
}
Bound read_bound(Checker *c, Type self, const Node *n, TraitUse use) {
    const Node *name = n->kind == N_GENERIC ? required(n, R_BASE) : n;
    const bool is_trait = use == TRAIT_ONLY || use == OF_PARAMETER;
    const Item *item = NULL;
    if (name->kind == N_FIELD ||
        (name->kind == N_NAME && !reserved_name(name_at(c, name->first)))) {
        item = item_at_path(c->module, name, read_module_path(c->module, name));
        if (!item) {
            return (Bound){0};
        }
    }
    if (!item || !((item->node->kind == N_TRAIT && use != EFFECT_ONLY) ||
                   (item->node->kind == N_EFFECT && !is_trait))) {
        const char *expected = use == OF_PARAMETER && item && type_name(item)
                                   ? "expected a trait, and this names a type: a value parameter "
                                     "has the language's own name after its colon, as `N: u32`"
                               : is_trait           ? "expected a trait"
                               : use == EFFECT_ONLY ? "expected an effect"
                                                    : "expected a trait or an effect";
        check_error(c, name, expected);
        return (Bound){0};
    }
    check_exposure(c->module, name->last, c->exposure, item);
    Trait *trait = item->value.trait;
    const size_t needed = trait->generics.count - 1;
    const Node *list = n->kind == N_GENERIC ? child(n, R_ARGS) : NULL;
    size_t written = 0;
    for (const Node *arg = list; arg; arg = arg->next) {
        if (arg->kind != N_STATED_TYPE) {
            ++written;
        } else if (use != BEHIND_DYN && use != OF_PARAMETER) {
            stated_elsewhere(c, arg);
            return (Bound){0};
        }
    }
    if (written != needed) {
        wrong_generic_count(c, n, trait->item->name, needed, needed, written);
        return (Bound){0};
    }
    Generics args = fresh_arguments(c->arena, trait->generics);
    args.args[0].type = self;
    bool valid = true;
    size_t i = 1;
    for (const Node *arg = list; arg; arg = arg->next) {
        if (arg->kind != N_STATED_TYPE) {
            const bool read =
                read_argument(c, arg, trait->item->name, args.params[i], &args.args[i]);
            valid = read && valid;
            ++i;
        }
    }
    Bound bound = {.trait = trait, .args = args, .at = n, .module = c->module};
    return valid && read_stated(c, n, &bound) ? bound : (Bound){0};
}
Type thread_type(Arena *arena, Type type, ThreadMarks marks) {
    if (marks != LOCAL_ONLY && type.kind != UNKNOWN) {
        type.threads = (uint8_t)marks;
        type.name =
            combine(arena, type.name, (marks == CAN_SEND || marks == BOTH_MARKS) ? " + Send" : "",
                    (marks == CAN_SHARE || marks == BOTH_MARKS) ? " + Sync" : "");
    }
    return type;
}
bool thread_marks(Checker *c, const Node *n, ThreadMarks *out) {
    bool valid = true;
    unsigned marks = 0;
    for (const Node *a = child(n, R_MARKS); a; a = a->next) {
        Trait *trait = read_bound(c, (Type){0}, a, TRAIT_ONLY).trait;
        if (!trait) {
            valid = false;
            continue;
        }
        if (trait->lang == LI_SEND) {
            marks |= (unsigned)CAN_SEND;
        } else if (trait->lang == LI_SYNC) {
            marks |= (unsigned)CAN_SHARE;
        } else {
            check_error(c, a, "a `fn` or a `dyn` type ends with `+ Send` and `+ Sync` alone");
            valid = false;
        }
    }
    *out = (ThreadMarks)marks;
    return valid;
}
// The most traits that one builds on, and that are gone through for the bounds of one type by what
// their associated types are bounded by: one in an associated type of itself, with an argument that
// grows, has no end.
enum { SUPERTRAITS_MAX = 1024, ASSOC_BOUNDS_MAX = 128 };
// Whether the bound is one that `p` had not.
static bool append_bound(Arena *arena, Parameter *p, Bound value) {
    Bound **tail = &p->bounds;
    while (*tail) {
        const Bound *b = *tail;
        if (b->trait == value.trait && same_arguments(b->args, value.args) &&
            (!value.stated.count ||
             (same_stated(b->stated, value.stated) && same_arguments(b->stated, value.stated)))) {
            return false;
        }
        tail = &(*tail)->next;
    }
    *tail = NEW(arena, Bound, 1);
    **tail = value;
    (*tail)->next = NULL;
    if (value.trait->lang == LI_COPY) {
        p->copyable = true;
    }
    return true;
}
// Adds the bounds of each associated type that stands for `type` in the body of an instance: those
// of the traits its function's parameters are bounded by, and of the traits these are bounded by in
// turn.
static void bounds_of_associated(Checker *c, Type type, Parameter *found) {
    // Compare instantiated bounds, so a cycle such as Part.Bits: Part ends when the type repeats.
    Parameter reached = {0};
    for (size_t i = 0; i < c->generics.count; ++i) {
        for (const Bound *b = c->generics.params[i]->bounds; b; b = b->next) {
            if (!is_effect(b->trait)) {
                const Bound bound = asked_by(c->arena, b, c->generics);
                (void)append_bound(c->arena, &reached, bound);
            }
        }
    }
    size_t left = ASSOC_BOUNDS_MAX;
    for (const Bound *goal = reached.bounds; goal && left; goal = goal->next) {
        const Item *item = goal->trait->item;
        bool associates = false;
        for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
            if (n->kind != N_ASSOC_TYPE) {
                continue;
            }
            associates = true;
            const Text name = spelling(item->module->syntax, token_of(n, R_NAME));
            const Type projected = project_type(goal, copy_text(c->arena, name), n);
            for (const Bound *b = type_parameter(projected)->bounds; b; b = b->next) {
                const Bound bound = asked_by(c->arena, b, c->generics);
                (void)append_bound(c->arena, &reached, bound);
                if (same_type(bound.args.args[0].type, type)) {
                    (void)append_bound(c->arena, found, bound);
                }
            }
        }
        left -= associates;
    }
}
const Bound *bounds_of(Checker *c, Type type) {
    Bound *found = NULL;
    if (type.kind == TYPE_PARAM) {
        found = type_parameter(type)->bounds;
    } else if (c->function && c->function->origin) {
        Parameter held = {0};
        for (size_t i = 0; i < c->generics.count; ++i) {
            if (!same_type(c->generics.args[i].type, type)) {
                continue;
            }
            for (const Bound *b = c->generics.params[i]->bounds; b; b = b->next) {
                // The type of an effect's implementation, which no value of the program's is of by
                // its bound.
                if (is_effect(b->trait)) {
                    continue;
                }
                (void)append_bound(c->arena, &held, asked_by(c->arena, b, c->generics));
            }
        }
        bounds_of_associated(c, type, &held);
        found = held.bounds;
    }
    bool iter = false;
    for (const Bound *b = found; b; b = b->next) {
        if (b->trait->lang == LI_INTO_ITERATOR) {
            return found;
        }
        if (b->trait->lang == LI_ITERATOR) {
            iter = true;
        }
    }
    const Item *into = c->checked->lang.items[LI_INTO_ITERATOR];
    if (iter && into && into->value.trait && into->value.trait->generics.count == 1) {
        Bound *first = NEW(c->arena, Bound, 1);
        *first = goal_for(c->arena, into->value.trait, type);
        first->next = found;
        return first;
    }
    return found;
}

// Notes that what a bound of `p` asks is not known: it may be that `p` is copied, in a program that
// has a `Copy` to be bounded by. What is wrong with the bound is told.
static void doubt_bound(const Checker *c, Parameter *p) {
    p->invalid_bound = true;
    if (c->checked->lang.items[LI_COPY]) {
        p->copyable = true;
    }
}
static void collect_bound(Checker *c, Parameter *p, Type type, const Node *constraint) {
    if (!constraint) {
        return;
    }
    if (constraint->kind == N_BINARY && tag_of(constraint, R_OP) == V_ADD) {
        collect_bound(c, p, type, required(constraint, R_LHS));
        collect_bound(c, p, type, required(constraint, R_RHS));
        return;
    }
    const bool header = c->reading_header;
    c->reading_header = true;
    Bound b = read_bound(c, type, constraint, OF_PARAMETER);
    c->reading_header = header;
    if (b.trait) {
        (void)append_bound(c->arena, p, b);
        hold_stated_bound(c, &b, p);
    } else {
        p->unread_bound = true;
        doubt_bound(c, p);
    }
}
// Adds what the bounds of `p` are bounded by in turn: no trait builds on itself. Whether it leaves
// off, as the bounds are more than `max`.
static bool inherit_up_to(Arena *arena, Parameter *p, size_t max) {
    size_t count = 0;
    for (const Bound *b = p->bounds; b; b = b->next) {
        ++count;
    }
    for (const Bound *b = p->bounds; b; b = b->next) {
        const Parameter *self = b->trait->generics.params[0];
        p->invalid_bound |= self->invalid_bound;
        p->copyable |= self->copyable;
        for (const Bound *s = b->trait->supers; s; s = s->next) {
            Bound sub = asked_by(arena, s, b->args);
            sub.inherited = true;
            count += append_bound(arena, p, sub);
        }
        if (count > max) {
            return true;
        }
    }
    return false;
}
static void inherit(Arena *arena, Parameter *p) {
    (void)inherit_up_to(arena, p, SIZE_MAX);
}
void associated_bounds(const Trait *trait, Generics args, Parameter *p, const Node *node) {
    const Item *item = trait->item;
    Checker c = item_context(trait->checked, item->module, args,
                             (Reading){.exposure = tag_of(item->node, R_VISIBILITY)});
    Type self = {.kind = TYPE_PARAM, .name = p->name, .data.parameter = p};
    for (const Node *attr = child(node, R_ATTRIBUTES); attr; attr = attr->next) {
        if (marker_kind(c.syntax, attr) == MARK_UNSIZED) {
            p->unsized = true;
        }
    }
    collect_bound(&c, p, self, child(node, R_BOUNDS));
    inherit(c.arena, p);
}
void read_bounds(Checker *c, Generics args, size_t first) {
    Generics old = c->generics;
    c->generics = args;
    for (size_t i = first; i < args.count; ++i) {
        Parameter *p = args.params[i];
        if (p->node->kind != N_TYPE_PARAM) {
            continue;
        }
        collect_bound(c, p, args.args[i].type, child(p->node, R_BOUND));
        inherit(c->arena, p);
    }
    c->generics = old;
}
void supertraits(Checker *c, Trait *trait) {
    const Generics g = trait->generics;
    const Item *item = trait->item;
    Checker own_context = item_context(c->checked, item->module, g,
                                       (Reading){.exposure = tag_of(item->node, R_VISIBILITY)});
    // Beside its own bound, a trait that is bounded by itself would be told as one that is not.
    Bound *own = g.params[0]->bounds;
    g.params[0]->bounds = NULL;
    collect_bound(&own_context, g.params[0], g.args[0].type, child(item->node, R_BOUNDS));
    trait->supers = g.params[0]->bounds;
    own->next = g.params[0]->bounds;
    g.params[0]->bounds = own;
}
// Whether a bound leads to `to`, by the bounds of its trait and of theirs.
static bool leads_to(const Bound *bound, const Trait *to) {
    Trait *last = bound->trait;
    last->reached_by = bound;
    last->next_reached = NULL;
    for (const Trait *t = last; t; t = t->next_reached) {
        if (t == to) {
            return true;
        }
        for (const Bound *b = t->supers; b; b = b->next) {
            if (b->trait->reached_by != bound) {
                last->next_reached = b->trait;
                last = b->trait;
                last->reached_by = bound;
                last->next_reached = NULL;
            }
        }
    }
    return false;
}
static void find_circles(Checker *c, Trait *trait) {
    const Item *item = trait->item;
    bool circular = false;
    for (Bound *b = trait->supers; b; b = b->next) {
        b->circular = leads_to(b, trait);
        circular = circular || b->circular;
    }
    if (circular) {
        doubt_bound(c, trait->generics.params[0]);
        diagnose(item->module->syntax,
                 (Problem){.span = item->at->span,
                           .text = combine(c->arena, "`", item->name,
                                           "` is bounded by itself, through its own bounds")});
    }
}
static void cut_circles(Trait *trait) {
    Bound *own = trait->generics.params[0]->bounds;
    for (Bound **at = &own->next; *at;) {
        if ((*at)->circular) {
            *at = (*at)->next;
        } else {
            at = &(*at)->next;
        }
    }
    trait->supers = own->next;
}
static bool has_too_many_supertraits(Arena *arena, const Trait *trait) {
    // Itself is among them.
    Parameter held = {0};
    (void)append_bound(arena, &held, *trait->generics.params[0]->bounds);
    return inherit_up_to(arena, &held, SUPERTRAITS_MAX + 1);
}
// Takes what each trait with too many that it builds on builds on. One that builds on such a trait
// has them too: it is told of the innermost, and what is left of the others is asked again. No
// circle is left, so there is an innermost one.
static void cut_long(Checker *c, Trait *const *traits, size_t count) {
    for (size_t i = 0; i < count; ++i) {
        traits[i]->builds_on_too_many = true;
    }
    for (bool found = true; found;) {
        found = false;
        for (size_t i = 0; i < count; ++i) {
            traits[i]->builds_on_too_many =
                traits[i]->builds_on_too_many && has_too_many_supertraits(c->arena, traits[i]);
        }
        for (size_t i = 0; i < count; ++i) {
            Trait *trait = traits[i];
            bool innermost = trait->builds_on_too_many;
            for (const Bound *b = trait->supers; b; b = b->next) {
                innermost = innermost && !b->trait->builds_on_too_many;
            }
            trait->cut = innermost;
        }
        for (size_t i = 0; i < count; ++i) {
            Trait *trait = traits[i];
            if (!trait->cut) {
                continue;
            }
            found = true;
            const Item *item = trait->item;
            diagnose(
                item->module->syntax,
                (Problem){.span = item->at->span,
                          .text = combine(c->arena, "`", item->name,
                                          "` builds on more than 1024 traits, one counted again "
                                          "for each other argument it is given")});
            trait->supers = trait->generics.params[0]->bounds->next = NULL;
            doubt_bound(c, trait->generics.params[0]);
        }
    }
}
static void settle_bounds(Arena *arena, Trait *trait) {
    Parameter *self = trait->generics.params[0];
    inherit(arena, self);
    trait->supers = self->bounds->next;
}
// Has each trait hold all its supertraits, with no circle among them and no more than a bound, and
// each `dyn` that a bound names. After it neither changes.
void settle_supertraits(Checker *c) {
    size_t count = 0;
    for (Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            for (const Item *item = m->scope->first; item; item = item->next) {
                count += item->node->kind == N_TRAIT;
            }
        }
    }
    Trait **traits = (Trait **)NEW(c->arena, Trait *, count);
    count = 0;
    for (Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            for (const Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind == N_TRAIT) {
                    traits[count++] = item->value.trait;
                }
            }
        }
    }
    for (size_t i = 0; i < count; ++i) {
        find_circles(c, traits[i]);
    }
    for (size_t i = 0; i < count; ++i) {
        cut_circles(traits[i]);
    }
    cut_long(c, traits, count);
    for (size_t i = 0; i < count; ++i) {
        settle_bounds(c->arena, traits[i]);
    }
    for (size_t i = 0; i < count; ++i) {
        settle_objects(c->arena, traits[i]);
    }
}
static Function *new_method(Checker *c, const Node *n, const char *prefix, Generics args,
                            Type owner) {
    const char *name = name_at(c, token_of(n, R_NAME));
    Function *f = NEW(c->arena, Function, 1);
    *f = (Function){.index = SIZE_MAX,
                    .name = combine(c->arena, prefix, ".", name),
                    .module = c->module,
                    .package = c->module->scope->package,
                    .node = n,
                    .owner = owner,
                    .generics = args,
                    .impl_count = args.count};
    if (!is_brought(f->package)) {
        enqueue(c->checked, f);
    }
    return f;
}
void nested_test(Checker *c, const Node *n) {
    const char *who = tag_of(n, R_KIND) == V_BENCH ? "a bench" : "a test";
    diagnose(
        c->syntax,
        (Problem){.span = token_of(n, R_NAME)->span,
                  .text = combine(c->arena, who, " stands in a module, and in no other item", "")});
}
const Node *trait_item(const Trait *trait, const char *name) {
    const Item *item = trait->item;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if ((n->kind == N_FN || n->kind == N_ASSOC_TYPE) && !extern_function(n) &&
            equals(spelling(item->module->syntax, token_of(n, R_NAME)), name)) {
            return n;
        }
    }
    return NULL;
}
const Token *earlier_member(const Syntax *syntax, const Node *parent, const Node *node) {
    const Text name = spelling(syntax, token_of(node, R_NAME));
    for (const Node *old = child(parent, R_ITEMS); old != node; old = old->next) {
        const bool declares = old->kind == N_FN
                                  ? !extern_function(old)
                                  : old->kind == N_ASSOC_TYPE && parent->kind != N_EFFECT;
        if (!declares) {
            continue;
        }
        const Token *other = token_of(old, R_NAME);
        if (same_text(name, spelling(syntax, other))) {
            return other;
        }
    }
    return NULL;
}
bool repeated_member(Checker *c, const Node *parent, const Node *node) {
    const Token *at = token_of(node, R_NAME);
    if (!check_member(c->syntax, node, name_at(c, at))) {
        return true;
    }
    const Token *old = earlier_member(c->syntax, parent, node);
    if (old) {
        redeclared(c->syntax, at, name_at(c, at), old);
    }
    return old != NULL;
}
void trait_items(Checker *c, Trait *trait) {
    const Generics g = trait->generics;
    const Item *item = trait->item;
    Checker header = item_context(c->checked, item->module, g,
                                  (Reading){.exposure = tag_of(item->node, R_VISIBILITY)});
    read_bounds(&header, g, 1);
    Function **tail = &trait->methods;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if (n->kind == N_TEST) {
            nested_test(c, n);
            continue;
        }
        if (is_effect(trait) && n->kind != N_FN) {
            check_error(c, n, "an effect holds functions alone");
            continue;
        }
        if (n->kind != N_FN && n->kind != N_ASSOC_TYPE) {
            check_error(c, n, "a trait holds functions and associated types alone");
            continue;
        }
        if (repeated_member(c, item->node, n)) {
            continue;
        }
        if (n->kind == N_ASSOC_TYPE) {
            const Token *at = token_of(n, R_NAME);
            if (child(n, R_TY)) {
                diagnose(c->syntax,
                         (Problem){.span = at->span,
                                   .text = combine(c->arena, "each impl states the type `",
                                                   name_at(c, at), "` is, and the trait none")});
            }
            // Its bounds are read, also where nothing asks for them.
            (void)project_type(g.params[0]->bounds, name_at(c, at), n);
            continue;
        }
        Function *f = new_method(c, n, item->name, g, g.args[0].type);
        f->trait = trait;
        *tail = f;
        tail = &f->next_method;
    }
}

Generics trait_arguments(const Bound *bound) {
    Generics args = bound->args;
    assert(args.count);
    ++args.args;
    ++args.params;
    --args.count;
    return args;
}
static Implementation *register_impl(Checker *c, const Node *n, Bound header) {
    Implementation *impl = NEW(c->arena, Implementation, 1);
    *impl =
        (Implementation){.header = header, .generics = c->generics, .module = c->module, .node = n};
    *c->checked->block_tail = impl;
    c->checked->block_tail = &impl->next_block;
    return impl;
}
bool implement(Checker *c, const Node *block) {
    const Node *name = required(block, R_IMPLEMENTED);
    const Node *at = required(block, R_TY);
    c->generics = parameters(c, (Generics){0}, block);
    read_bounds(c, c->generics, 0);
    c->reading_header = true;
    c->indirect = true;
    Type owner = type_expression(c, at);
    const Bound header = read_bound(c, owner, name, TRAIT_OR_EFFECT);
    c->indirect = false;
    c->reading_header = false;
    if (owner.kind == UNKNOWN || !header.trait) {
        return false;
    }
    Type bare = owner;
    while (reference(bare)) {
        assert(element_if_any(bare));
        bare = *element_of(bare);
    }
    if (bare.kind == TUPLE_TYPE) {
        check_error(c, at,
                    "a tuple with fields has no traits and no methods of its own: a struct does");
        return false;
    }
    const char *full = bound_name(c->arena, &header);
    const char *prefix = combine(c->arena, combine(c->arena, "<", owner.name, " as "), full, ">");
    Implementation *impl = register_impl(c, block, header);
    Function **tail = &impl->methods;
    Association **next_type = &impl->associated;
    for (const Node *n = child(block, R_ITEMS); n; n = n->next) {
        if ((n->kind != N_FN && n->kind != N_ASSOC_TYPE) || repeated_member(c, block, n)) {
            continue;
        }
        if (n->kind == N_ASSOC_TYPE) {
            const Token *token = token_of(n, R_NAME);
            const char *id = name_at(c, token);
            if (child(n, R_BOUNDS) || child(n, R_ATTRIBUTES)) {
                const char *start = combine(c->arena, "`", id,
                                            "` is bounded and marked where its trait declares it, "
                                            "and an impl states its type alone: `type ");
                diagnose(c->syntax, (Problem){.span = token->span,
                                              .text = combine(c->arena, start, id, " = ...`")});
            }
            const bool states = child(n, R_TY) != NULL;
            if (!states) {
                const char *start =
                    combine(c->arena, "`", id, "` of an impl states its type: `type ");
                diagnose(c->syntax, (Problem){.span = token->span,
                                              .text = combine(c->arena, start, id, " = ...`")});
            }
            Association *binding = NEW(c->arena, Association, 1);
            *binding = (Association){
                .node = n, .name = id, .given = {.type = unknown_type(), .is_read = !states}};
            *next_type = binding;
            next_type = &binding->next;
            continue;
        }
        Function *f = new_method(c, n, prefix, c->generics, owner);
        f->implementation = impl;
        *tail = f;
        tail = &f->next_method;
    }
    return true;
}
void derive(Checker *c, const Item *item) {
    for (const Node *a = child(item->node, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(c->syntax, a) != MARK_DERIVE) {
            continue;
        }
        for (const Node *name = child(required(a, R_VALUE), R_ARGS); name; name = name->next) {
            const Generics g = parameters(c, (Generics){0}, item->node);
            Generics fields = item->value.record->generics;
            fields.args = g.args;
            Type owner = record_instance(c->arena, item->value.record, fields);
            c->generics = g;
            c->reading_header = true;
            Bound header = read_bound(c, owner, name, TRAIT_ONLY);
            c->reading_header = false;
            c->generics = (Generics){0};
            if (!header.trait) {
                continue;
            }
            read_bounds(c, g, 0);
            for (size_t i = 0; i < g.count; ++i) {
                if (g.params[i]->node->kind != N_TYPE_PARAM) {
                    continue;
                }
                // By the trait with the arguments the derive gives it.
                Bound bound = header;
                Argument *args = NEW(c->arena, Argument, header.args.count);
                memcpy(args, header.args.args, header.args.count * sizeof(*args));
                args[0] = g.args[i];
                bound.args.args = args;
                (void)append_bound(c->arena, g.params[i], bound);
                inherit(c->arena, g.params[i]);
            }
            c->generics = g;
            (void)register_impl(c, item->node, header);
            c->generics = (Generics){0};
        }
    }
}
