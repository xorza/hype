#include "comptime.h"
#include "instance.h"
#include "reflection.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    Checker *c;
    const Binding *outer;
    TypeKind via;
    const Expr *source;
    bool taking;
} Pattern;

static Expr *read_pattern(Pattern p, const Node *n, Type type);
static const Binding *find(const Binding *head, const Binding *outer, const char *name) {
    for (const Binding *b = head; b != outer; b = b->outer) {
        if (!strcmp(name, b->name)) {
            return b;
        }
    }
    return NULL;
}
static Expr *bound(Pattern p, const Node *n, Type type) {
    Checker *c = p.c;
    const Type held = p.via == UNKNOWN ? type : reference_to(c->arena, p.via, type);
    Binding *b = bind_local(c, n, held);
    if (b->name[0] >= 'A' && b->name[0] <= 'Z') {
        const char *start =
            combine(c->arena, "a pattern binds `", b->name, "` to any value: a variant is `.");
        diagnose(c->syntax, (Problem){.span = b->at->span,
                                      .text = combine(
                                          c->arena, start, b->name,
                                          "`, and a name for a value starts with a small letter")});
    }
    const Binding *old = find(b->outer, p.outer, b->name);
    if (old) {
        const bool earlier = old->at->span.start < b->at->span.start;
        redeclared(c->syntax, earlier ? b->at : old->at, b->name, earlier ? old->at : b->at);
    }
    if (p.via == MUT_REF && behind_reference(p.source)) {
        for (const Expr *base = p.source; base; base = base->first) {
            if (base->kind == DEREF && base->first->type.kind == SHARED_REF) {
                check_error(c, n,
                            "this is behind a `&`, and only a `&mut` changes what it refers to");
                break;
            }
        }
    }
    if (p.via != UNKNOWN && b->mutable) {
        diagnose(
            c->syntax,
            (Problem){.span = b->at->span,
                      .text = combine(c->arena, "the pattern binds this name as a `", held.name,
                                      "` to a part of what it matches, and takes no `mut` there")});
    }
    if (!p.taking && p.via == UNKNOWN && !copyable(type)) {
        check_error(
            c, n,
            behind_reference(p.source)
                ? "this is behind a reference, and what is not copyable is not moved out of one"
                : combine(
                      c->arena, "`", type.name,
                      "` is not copyable, and is taken out only of a value given with `.move()`"));
    }
    Expr *e = make_expr(c, n, BOUND, type, NULL);
    e->value.binding = b;
    return e;
}
static void share_names(Pattern p, Expr *e, Binding *first, const Binding *outer) {
    if (e->kind == BOUND) {
        Binding *b = e->value.binding;
        Binding *other = first;
        while (other != outer && strcmp(other->name, b->name) != 0) {
            other = other->outer;
        }
        if (other == outer) {
            check_error(p.c, e->node,
                        combine(p.c->arena, "this side of `|` binds `", b->name,
                                "`, and the first does not"));
            return;
        }
        if (other->mutable != b->mutable) {
            diagnose(p.c->syntax, (Problem){.span = b->at->span,
                                            .text = combine(p.c->arena, "the sides of `|` bind `",
                                                            b->name, "` as `mut` and not")});
        } else if (!same_type(b->type, other->type)) {
            const char *head = combine(p.c->arena, "expected `", other->type.name, "`, found `");
            check_error(p.c, e->node, combine(p.c->arena, head, b->type.name, "`"));
        }
        e->value.binding = other;
    }
    for (Expr *child_expr = e->first; child_expr; child_expr = child_expr->next) {
        share_names(p, child_expr, first, outer);
    }
}
static bool either(const Node *n) {
    return n->kind == N_BINARY && tag_of(n, R_OP) == V_BIT_OR;
}
static Expr *alternatives(Pattern p, const Node *n, Type type) {
    Checker *c = p.c;
    size_t count = 1;
    for (const Node *op = n; either(op); op = required(op, R_LHS)) {
        ++count;
    }
    const Node **arms = (const Node **)NEW(c->arena, const Node *, count);
    const Node *part = n;
    for (size_t i = count - 1; i; --i) {
        arms[i] = required(part, R_RHS);
        part = required(part, R_LHS);
    }
    arms[0] = part;
    Binding *outer = c->bindings, *history = c->history;
    Expr *e = make_expr(c, n, ALTERNATIVE, type, read_pattern(p, arms[0], type));
    Binding *first = c->bindings, *after = c->history;
    Expr **tail = &e->first->next;
    for (size_t i = 1; i < count; i++) {
        c->history = history;
        c->bindings = outer;
        *tail = read_pattern(p, arms[i], type);
        for (const Binding *b = first; b != outer; b = b->outer) {
            if (!find(c->bindings, outer, b->name)) {
                check_error(c, arms[i],
                            combine(c->arena, "the first side of `|` binds `", b->name,
                                    "`, and this one does not"));
            }
        }
        share_names(p, *tail, first, outer);
        tail = &(*tail)->next;
    }
    c->bindings = first;
    c->history = after;
    return e;
}
static Expr *aggregate(Pattern p, const Node *n, Type type, const Variant *variant) {
    Checker *c = p.c;
    const Record *record = type.record;
    const size_t count = variant ? variant->count : record->count;
    const size_t start = variant ? variant->start : 0;
    const Node **patterns = (const Node **)NEW(c->arena, const Node *, count);
    for (size_t i = 0; i < count; i++) {
        patterns[i] = NULL;
    }
    const Node *fields = child(n, type.kind == TUPLE_TYPE ? R_FIELDS : R_ARGS);
    const Node *rest = NULL;
    const size_t before = c->syntax->error_count;
    for (const Node *field = fields; field; field = field->next) {
        if (field->kind == N_REST) {
            if (field->next) {
                check_error(c, field, "`..` stands last, after the fields the pattern names");
            }
            rest = field;
            continue;
        }
        const Member *m = named_field(c, type, variant, field);
        if (!m) {
            continue;
        }
        if (patterns[m->index - start]) {
            duplicate_field(c, field->first, m->name);
            continue;
        }
        patterns[m->index - start] = field->kind == N_LABELED ? required(field, R_VALUE) : field;
    }
    if (!rest && type.kind == STRUCT_TYPE &&
        record->item->module->scope->package != c->function->package) {
        check_error(
            c, n,
            combine(
                c->arena, "`", type.record->item->name,
                "` is of another package, which may give it a field: its pattern ends in `..`"));
    }
    const bool complete = rest || before != c->syntax->error_count;
    const ExprKind kind = variant ? VARIANT : type.kind == TUPLE_TYPE ? TUPLE : STRUCT;
    Expr *out = make_expr(c, n, kind, type, NULL);
    out->value.variant = variant;
    Expr **tail = &out->first;
    for (size_t i = 0; i < count; i++) {
        const Member *m = &record->members[start + i];
        const Node *binding = patterns[i];
        if (!binding && !complete) {
            check_error(c, n, combine(c->arena, "the field `", m->name, "` is missing"));
        }
        if (!binding && rest && p.taking && type.kind == STRUCT_TYPE && record->must_close) {
            check_default_visibility(c->module, rest, record->item->module, m);
        }
        *tail = binding ? read_pattern(p, binding, m->type)
                        : make_expr(c, rest ? rest : n, WILD, m->type, NULL);
        (*tail)->label = m;
        tail = &(*tail)->next;
    }
    return out;
}
static Expr *read_pattern(Pattern p, const Node *n, Type type) {
    Checker *c = p.c;
    if (n->kind == N_PAREN) {
        return read_pattern(p, required(n, R_INNER), type);
    }
    if (either(n)) {
        return alternatives(p, n, type);
    }
    const bool implicit =
        n->kind == N_NAME && implicit_variant(spelling(c->syntax, n->first)) != LI_NONE;
    if (n->kind == N_WILDCARD || type.kind == UNKNOWN) {
        if (n->kind == N_NAME && !implicit) {
            return bound(p, n, type);
        }
        if (implicit || (n->kind == N_CALL && required(n, R_CALLEE)->kind == N_NAME)) {
            (void)constructor(c, n, type);
        }
        for (const Node *a = child(n, R_ARGS); a; a = a->next) {
            (void)read_pattern(p, a->kind == N_LABELED ? required(a, R_VALUE) : a, type);
        }
        return make_expr(c, n, WILD, type, NULL);
    }
    if ((n->kind == N_NAME && !implicit) || n->kind == N_MUT_BIND) {
        return bound(p, n, type);
    }
    if (reference(type) && !(type.element->kind == STR_TYPE && n->kind == N_STR)) {
        if (p.via != SHARED_REF) {
            p.via = type.kind;
        }
        return make_expr(c, n, DEREF, type, read_pattern(p, n, *type.element));
    }
    const Turn *turn = n->kind == N_CALL ? turn_named(c, required(n, R_CALLEE)) : NULL;
    if (turn && turn->value.variant) {
        const Variant *v = turn->value.variant;
        if (!same_type(type, turn->value.owner) || !arguments(c, n, 1)) {
            if (!same_type(type, turn->value.owner)) {
                check_error(c, n, "expected a pattern");
            }
            return make_expr(c, n, WILD, type, NULL);
        }
        const Node *pat = required(n, R_ARGS);
        Expr *e = make_expr(c, n, VARIANT, type, NULL);
        e->value.variant = v;
        Expr **tail = &e->first;
        if (pat->kind != N_NAME && pat->kind != N_WILDCARD) {
            check_error(c, pat, "expected a name");
            return e;
        }
        for (size_t i = 0; i < v->count; ++i) {
            const Member *field = &type.record->members[v->start + i];
            Pattern part = p;
            if (i) {
                part.outer = c->bindings;
            }
            Expr *value = read_pattern(part, pat, field->type);
            if (value->kind == BOUND) {
                value->value.binding->payload = field;
            }
            value->label = field;
            *tail = value;
            tail = &value->next;
        }
        return e;
    }
    if (n->kind == N_TUPLE) {
        if (type.kind == TUPLE_TYPE) {
            return aggregate(p, n, type, NULL);
        }
        check_error(
            c, n, combine(c->arena, "`", type.name, "` is no tuple, and this pattern matches one"));
    } else if (implicit || n->kind == N_CALL || n->kind == N_FIELD || n->kind == N_VARIANT_NAME) {
        const Constructor ctor = constructor(c, n, type);
        if (ctor.variant) {
            if (type.kind == NEVER) {
                return aggregate(p, n, ctor.type, ctor.variant);
            }
            if (type.kind == ENUM_TYPE && ctor.type.record->item == type.record->item) {
                return aggregate(p, n, type, ctor.variant);
            }
            const char *head = combine(c->arena, "expected `", type.name, "`, found `");
            const Record *record = ctor.type.record;
            const char *name = ctor.type.name;
            if (record == record->item->value.record && record->generics.count) {
                Generics args = fresh_arguments(c->arena, record->generics);
                for (size_t i = 0; i < args.count; ++i) {
                    args.args[i].type = (Type){.name = "_"};
                }
                name = instance_name(c->arena, record->item->name, args);
            }
            check_error(c, n, combine(c->arena, head, name, "`"));
            for (const Node *a = child(n, R_ARGS); a; a = a->next) {
                (void)read_pattern(p, a->kind == N_LABELED ? required(a, R_VALUE) : a,
                                   (Type){.name = "?"});
            }
        } else if (!ctor.base) {
            const Node *callee = n->kind == N_CALL ? required(n, R_CALLEE) : n;
            if (callee->kind == N_VARIANT_NAME) {
                check_error(c, callee,
                            combine(c->arena, "this names a variant of what is matched, which is `",
                                    type.name, "`, and no enum"));
            } else {
                const Node *id = callee->kind == N_BRACKET ? required(callee, R_BASE) : callee;
                const Item *item = lookup_item(c->module, id);
                if (type_name(item)) {
                    Type named = named_type(c, item, callee);
                    if (named.kind == STRUCT_TYPE && same_type(named, type)) {
                        return aggregate(p, n, type, NULL);
                    }
                    if (named.kind != UNKNOWN) {
                        check_error(c, n, "expected a pattern");
                    }
                } else if (item && item->node && item->node->kind == N_STRUCT) {
                    if (n->kind != N_CALL) {
                        check_error(c, n,
                                    combine(c->arena, "`", item->name,
                                            "` is a struct, written with its fields in `()`"));
                        return make_expr(c, n, WILD, type, NULL);
                    }
                    if (type.kind == NEVER || callee->kind == N_BRACKET) {
                        Type found = read_instance(c, item, n);
                        if (found.kind == UNKNOWN) {
                            return make_expr(c, n, WILD, type, NULL);
                        }
                        if (type.kind == NEVER || same_type(type, found)) {
                            return aggregate(p, n, found, NULL);
                        }
                    } else if (type.kind == STRUCT_TYPE && type.record->item->node == item->node) {
                        return aggregate(p, n, type, NULL);
                    }
                    const char *head = combine(c->arena, "expected `", type.name, "`, found `");
                    check_error(c, n, combine(c->arena, head, item->name, "`"));
                } else if (item) {
                    check_error(c, n, "expected a pattern");
                }
            }
        }
    } else if (n->kind == N_TRUE || n->kind == N_FALSE || n->kind == N_CHAR || n->kind == N_STR ||
               n->kind == N_UNIT || n->kind == N_INT || n->kind == N_FLOAT ||
               (n->kind == N_UNARY && tag_of(n, R_OP) == V_NEG)) {
        if (n->kind == N_STR) {
            text_equality(c, n);
        }
        return check_as(c, n, type, GIVEN);
    } else {
        check_error(c, n, "expected a pattern");
    }
    return make_expr(c, n, WILD, type, NULL);
}
bool destructures(Checker *c, const Node *pattern) {
    while (pattern->kind == N_PAREN || either(pattern)) {
        if (either(pattern)) {
            if (destructures(c, required(pattern, R_RHS))) {
                return true;
            }
            pattern = required(pattern, R_LHS);
        } else {
            pattern = required(pattern, R_INNER);
        }
    }
    return pattern->kind == N_CALL || pattern->kind == N_FIELD || pattern->kind == N_VARIANT_NAME ||
           pattern->kind == N_TUPLE ||
           (pattern->kind == N_NAME &&
            implicit_variant(spelling(c->syntax, pattern->first)) != LI_NONE);
}
Expr *pattern_subject(Checker *c, Expr *value) {
    if (!is_place(value) && has_destructor(value->type)) {
        moved_part(c, value->node, value->type);
    }
    if (is_place(value) && must_close(value->type) && !behind_reference(value)) {
        return given(c, value, value->type, RETURNED);
    }
    return value;
}
Expr *check_pattern(Checker *c, const Node *pat, const Expr *value, const Binding *outer) {
    Pattern p = {.c = c, .outer = outer, .source = value, .taking = !is_place(value)};
    return read_pattern(p, pat, value->type);
}
enum { ALTERNATIVES_MAX = 1024 };
static size_t combinations(const Expr *p) {
    const bool either_side = p->kind == ALTERNATIVE;
    size_t count = either_side ? 0 : 1;
    for (const Expr *field = p->first; field; field = field->next) {
        const size_t choices = combinations(field);
        count = either_side ? count + choices : count * choices;
        if (count > ALTERNATIVES_MAX) {
            return ALTERNATIVES_MAX + 1;
        }
    }
    return count;
}
static Shape *expand(Arena *arena, const Expr *p, size_t count, size_t total, size_t index) {
    Shape *fields = NEW(arena, Shape, count);
    for (size_t i = 0; i < count; i++, p = p->next) {
        assert(p);
        const size_t n = combinations(p);
        total /= n;
        size_t pick = index / total;
        index %= total;
        const Expr *item = p, *side = NULL;
        while (item->kind == ALTERNATIVE) {
            for (side = item->first; side; side = side->next) {
                const size_t width = combinations(side);
                if (pick < width) {
                    break;
                }
                pick -= width;
            }
            if (!side) {
                abort();
            }
            item = side;
        }
        fields[i] = (Shape){.pattern = item, .side = side};
        if (item->first) {
            size_t width = 0;
            for (const Expr *arg = item->first; arg; arg = arg->next) {
                ++width;
            }
            fields[i].fields = expand(arena, item->first, width, combinations(item), pick);
        }
    }
    return fields;
}
bool expand_patterns(Checker *c, Expr *arm, size_t arity) {
    size_t count = 1;
    const Expr *p = arm->first;
    for (size_t i = 0; i < arity; ++i, p = p->next) {
        count *= combinations(p);
        if (count > ALTERNATIVES_MAX) {
            return false;
        }
    }
    arm->value.arm.count = count;
    Shape **rows = (Shape **)NEW(c->arena, Shape *, count);
    arm->value.arm.rows = rows;
    for (size_t i = 0; i < count; i++) {
        rows[i] = expand(c->arena, arm->first, arity, count, i);
    }
    return true;
}
