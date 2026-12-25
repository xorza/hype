#include "comptime.h"
#include "inference.h"
#include "instance.h"
#include "names.h"
#include "reflection.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    Checker *c;
    const Binding *outer;
    TypeKind via;
    const Expr *source;
    enum { NO_ALTERNATIVE, FIRST_SIDE, LATER_SIDE } side;
    bool taking, never;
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
static void constant_pattern(Checker *c, Span span, const Module *module, Span declared) {
    const char *name = copy_text(c->arena, span_text(c->syntax, span));
    const char *start = combine(c->arena, "`", name,
                                "` is a constant, and a name in a pattern "
                                "is a new one: compare with it, as `n if n == ");
    diagnose(c->syntax, (Problem){.span = span,
                                  .text = combine(c->arena, start, name,
                                                  "` does, or give what is bound another name"),
                                  .note_file = &module->syntax.file,
                                  .note_span = declared,
                                  .note = "declared here"});
}
static bool shadows_constant(Checker *c, const Binding *b) {
    const char *name = b->name;
    const Span span = b->at->span;
    const Binding *binding = shadowed_binding(c, b);
    if (binding) {
        if (!binding->constant) {
            return false;
        }
        constant_pattern(c, span, c->module, binding->at->span);
        return true;
    }
    const Parameter *param = parameter_named(c->generics, name);
    if (param && param->node && param->node->kind == N_VALUE_PARAM) {
        constant_pattern(c, span, c->module, span_of(param->node));
        return true;
    }
    const Item *item = item_named(c->module, name);
    if (item && item->node && item->node->kind == N_COMPTIME_LET && !type_name(item)) {
        constant_pattern(c, span, item->module, token_of(item->node, R_NAME)->span);
        return true;
    }
    return false;
}
Binding *pattern_binding(Checker *c, const Node *n, Type type) {
    Binding *b = bind_local(c, n, type);
    if (!shadows_constant(c, b) && b->name[0] >= 'A' && b->name[0] <= 'Z') {
        const char *start =
            combine(c->arena, "a pattern binds `", b->name, "` to any value: a variant is `.");
        diagnose(c->syntax, (Problem){.span = b->at->span,
                                      .text = combine(
                                          c->arena, start, b->name,
                                          "`, and a name for a value starts with a small letter")});
    }
    return b;
}
static Expr *bound(Pattern p, const Node *n, Type type) {
    Checker *c = p.c;
    const Type held = p.via == UNKNOWN ? type : reference_to(c->arena, p.via, type);
    Binding *b = pattern_binding(c, n, held);
    const Binding *old = find(b->outer, p.outer, b->name);
    if (old) {
        const bool earlier = old->at->span.start < b->at->span.start;
        redeclared(c->syntax, earlier ? b->at : old->at, b->name, earlier ? old->at : b->at);
    } else if (p.side != LATER_SIDE) {
        check_name(c->syntax, b->at, b->name);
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
        }
        (void)require_type(p.c, e->node, other->type, b->type);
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
    if (p.side == NO_ALTERNATIVE) {
        p.side = FIRST_SIDE;
    }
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
    size_t before = c->syntax->error_count;
    Expr *e = make_expr(c, n, ALTERNATIVE, type, read_pattern(p, arms[0], type));
    if (before != c->syntax->error_count || e->first->type.kind == UNKNOWN) {
        e->type = (Type){.name = "?"};
    }
    p.side = LATER_SIDE;
    Binding *first = c->bindings, *after = c->history;
    Expr **tail = &e->first->next;
    for (size_t i = 1; i < count; i++) {
        c->history = history;
        c->bindings = outer;
        before = c->syntax->error_count;
        *tail = read_pattern(p, arms[i], type);
        if (before != c->syntax->error_count || (*tail)->type.kind == UNKNOWN) {
            e->type = (Type){.name = "?"};
        }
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
static const Item *pattern_item(Checker *c, const Node *id) {
    const Node *base = id->kind == N_FIELD ? required(id, R_BASE) : id;
    const Node *head = base->kind == N_BRACKET ? required(base, R_BASE) : base;
    const char *name = copy_text(c->arena, spelling(c->syntax, head->first));
    const Item *item = item_named(c->module, name);
    if (head->kind == N_NAME && id->kind == N_FIELD && item && item->node &&
        item->node->kind == N_FILE) {
        return lookup_item(c->module, id);
    }
    if (head->kind != N_NAME && head->kind != N_FIELD) {
        check_error(c, base, "expected a type");
        return NULL;
    }
    if (primitive(name).kind != UNKNOWN || !strcmp(name, "Self") ||
        parameter_named(c->generics, name)) {
        check_error(c, base, "expected a type");
        return NULL;
    }
    const Item *declared = lookup_item(c->module, head);
    if (id->kind != N_FIELD || !declared || !declared->node) {
        return declared;
    }
    check_error(c, base, "expected a type");
    return NULL;
}
static void patterns_alone(Pattern p, const Node *n) {
    for (const Node *a = child(n, n->kind == N_TUPLE ? R_FIELDS : R_ARGS); a; a = a->next) {
        if (a->kind != N_REST) {
            (void)read_pattern(p, a->kind == N_LABELED ? required(a, R_VALUE) : a,
                               (Type){.name = "?"});
        }
    }
}
static Expr *aggregate(Pattern p, const Node *n, Type type, const Variant *variant) {
    Checker *c = p.c;
    const Record *record = record_of(type);
    if (!variant && record->invalid_fields) {
        c->function->invalid = true;
        patterns_alone(p, n);
        return make_expr(c, n, WILD, (Type){.name = "?"}, NULL);
    }
    const size_t count = variant ? variant->count : record->count;
    const size_t start = variant ? variant->start : 0;
    const Node **patterns = (const Node **)NEW(c->arena, const Node *, count);
    for (size_t i = 0; i < count; i++) {
        patterns[i] = NULL;
    }
    const Node *fields = child(n, type.kind == TUPLE_TYPE ? R_FIELDS : R_ARGS);
    const Node *rest = NULL;
    bool labeled = true;
    for (const Node *field = fields; field; field = field->next) {
        if (field->kind == N_REST) {
            if (field->next) {
                check_error(c, field, "`..` stands last, after the fields the pattern names");
            }
            rest = field;
            continue;
        }
        const Member *m = named_field(c, (Constructor){.type = type, .variant = variant}, field);
        if (!m) {
            if (field->kind == N_COMPTIME) {
                check_error(c, field, "expected a pattern");
            } else {
                const Node *value = field->kind == N_LABELED ? required(field, R_VALUE) : field;
                (void)read_pattern(p, value, (Type){.name = "?"});
            }
            if (field->kind != N_LABELED || (variant && count == 1)) {
                labeled = false;
            }
            continue;
        }
        if (patterns[m->index - start]) {
            duplicate_field(c, field->first->span, m->name);
            continue;
        }
        patterns[m->index - start] = field->kind == N_LABELED ? required(field, R_VALUE) : field;
    }
    const bool foreign =
        type.kind == STRUCT_TYPE && record->item->module->scope->package != c->function->package;
    if (!rest && foreign) {
        check_error(
            c, n,
            combine(
                c->arena, "`", record_of(type)->item->name,
                "` is of another package, which may give it a field: its pattern ends in `..`"));
    }
    const bool complete = rest || !labeled || foreign;
    const Type matched = p.never ? primitive("Never") : type;
    const ExprKind kind = p.never                   ? STRUCT
                          : variant                 ? VARIANT
                          : type.kind == TUPLE_TYPE ? TUPLE
                                                    : STRUCT;
    Expr *out = make_expr(c, n, kind, matched, NULL);
    out->value.variant = variant;
    Expr **tail = &out->first;
    bool rest_visible = rest && type.kind == STRUCT_TYPE;
    for (size_t i = 0; i < count; i++) {
        const Member *m = &record->members[start + i];
        const Node *binding = patterns[i];
        if (!binding && !complete) {
            check_error(c, n, combine(c->arena, "the field `", m->name, "` is missing"));
        }
        if (!binding && rest_visible) {
            rest_visible = check_field_visibility(c, type, m, span_of(rest), IMPLICIT_FIELD);
        }
        const Type field_type = p.never ? matched : m->type;
        *tail = binding ? read_pattern(p, binding, field_type)
                        : make_expr(c, rest ? rest : n, WILD, field_type, NULL);
        (*tail)->label = p.never ? NULL : m;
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
        if (type.kind == UNKNOWN) {
            c->function->invalid = true;
        }
        if ((n->kind == N_NAME && !implicit) || n->kind == N_MUT_BIND) {
            return bound(p, n, type);
        }
        if (implicit || n->kind == N_CALL || n->kind == N_FIELD) {
            const Constructor named = constructor(c, n, type, PATTERN_CONSTRUCTOR);
            if (named.variant && !record_of(named.type)->generics.count) {
                return aggregate(p, n, named.type, named.variant);
            }
            if (!named.base && (n->kind == N_CALL || n->kind == N_FIELD)) {
                const Node *callee = n->kind == N_CALL ? required(n, R_CALLEE) : n;
                const Node *id = callee->kind == N_BRACKET ? required(callee, R_BASE) : callee;
                const Item *item = id->kind == N_VARIANT_NAME ? NULL : pattern_item(c, id);
                if (item && item->node && item->node->kind == N_STRUCT &&
                    !item->value.record->generics.count) {
                    const Type known = declared_type(c, item, n);
                    if (known.kind == STRUCT_TYPE) {
                        return aggregate(p, n, known, NULL);
                    }
                }
            }
        }
        patterns_alone(p, n);
        return make_expr(c, n, WILD, type, NULL);
    }
    if ((n->kind == N_NAME && !implicit) || n->kind == N_MUT_BIND) {
        return bound(p, n, type);
    }
    if (n->kind == N_FIELD) {
        const Item *item = pattern_constant(c, n);
        if (item) {
            constant_pattern(c, span_of(n), item->module, token_of(item->node, R_NAME)->span);
            return make_expr(c, n, WILD, type, NULL);
        }
    }
    if (!known_for(c, type, LI_NONE, n)) {
        return make_expr(c, n, WILD, (Type){.name = "?"}, NULL);
    }
    if (reference(type)) {
        if (p.via != SHARED_REF) {
            p.via = type.kind;
        }
        return make_expr(c, n, DEREF, type, read_pattern(p, n, *element_of(type)));
    }
    const Turn *turn = n->kind == N_CALL ? turn_named(c, required(n, R_CALLEE)) : NULL;
    if (turn && turn->value.kind == REFLECT_VARIANT) {
        ++c->variant_patterns;
        const Variant *v = turn->value.part.variant;
        if (!same_type(type, turn->value.owner)) {
            require_type(c, n, type, turn->value.owner);
            return make_expr(c, n, WILD, type, NULL);
        }
        const Node *pat = child(n, R_ARGS);
        if (!pat || pat->next ||
            (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE) ||
            (pat->kind != N_NAME && pat->kind != N_MUT_BIND && pat->kind != N_WILDCARD)) {
            check_error(
                c, n, "the pattern of a loop's variant takes one name for all it holds, as `v(a)`");
            return make_expr(c, n, WILD, type, NULL);
        }
        if (p.side != NO_ALTERNATIVE && pat->kind != N_WILDCARD) {
            const Token *at = pat->kind == N_NAME ? pat->first : token_of(pat, R_NAME);
            const char *name = copy_text(c->arena, spelling(c->syntax, at));
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = combine(c->arena, "`", name,
                                               "` stands for all that one variant holds, and the "
                                               "sides of `|` bind the same names")});
            return make_expr(c, n, WILD, type, NULL);
        }
        Expr *e = make_expr(c, n, VARIANT, type, NULL);
        e->value.variant = v;
        Expr **tail = &e->first;
        if (!v->count && pat->kind != N_WILDCARD) {
            Binding *name = pattern_binding(c, pat, (Type){.name = "()", .kind = UNIT});
            check_name(c->syntax, name->at, name->name);
            name->payload = e;
        }
        for (size_t i = 0; i < v->count; ++i) {
            const Member *field = &record_of(type)->members[v->start + i];
            Pattern part = p;
            if (i) {
                part.outer = c->bindings;
            }
            Expr *value = read_pattern(part, pat, field->type);
            if (value->kind == BOUND) {
                value->value.binding->payload = e;
            }
            value->label = field;
            *tail = value;
            tail = &value->next;
        }
        return e;
    }
    p.never = type.kind == NEVER;
    if (p.never && (n->kind == N_TUPLE || n->kind == N_UNIT)) {
        Expr *out = make_expr(c, n, STRUCT, type, NULL);
        Expr **tail = &out->first;
        for (const Node *field = child(n, R_FIELDS); field; field = field->next) {
            if (field->kind != N_REST) {
                const Node *value = field->kind == N_LABELED ? required(field, R_VALUE) : field;
                *tail = read_pattern(p, value, type);
                tail = &(*tail)->next;
            }
        }
        return out;
    }
    if (n->kind == N_TUPLE) {
        if (type.kind == TUPLE_TYPE) {
            return aggregate(p, n, type, NULL);
        }
        check_error(
            c, n, combine(c->arena, "`", type.name, "` is no tuple, and this pattern matches one"));
        return read_pattern(p, n, (Type){.name = "?"});
    } else if (implicit || n->kind == N_CALL || n->kind == N_FIELD || n->kind == N_VARIANT_NAME) {
        const Constructor ctor = constructor(c, n, type, PATTERN_CONSTRUCTOR);
        if (ctor.variant) {
            if (type.kind == NEVER) {
                return aggregate(p, n, ctor.type, ctor.variant);
            }
            if (type.kind == ENUM_TYPE && record_of(ctor.type)->item == record_of(type)->item) {
                return aggregate(p, n, type, ctor.variant);
            }
            const char *head = combine(c->arena, "expected `", type.name, "`, found `");
            const Record *record = record_of(ctor.type);
            const char *name = ctor.type.name;
            if (record == record->item->value.record && record->generics.count) {
                Generics args = fresh_arguments(c->arena, record->generics);
                for (size_t i = 0; i < args.count; ++i) {
                    args.args[i].type = (Type){.name = "_"};
                }
                name = instance_name(c->arena, record->item->name, args);
            }
            check_error(c, n, combine(c->arena, head, name, "`"));
        } else if (!ctor.base) {
            const Node *callee = n->kind == N_CALL ? required(n, R_CALLEE) : n;
            if (callee->kind == N_VARIANT_NAME) {
                check_error(c, callee,
                            combine(c->arena, "this names a variant of what is matched, which is `",
                                    type.name, "`, and no enum"));
            } else {
                const Node *id = callee->kind == N_BRACKET ? required(callee, R_BASE) : callee;
                const Item *item = pattern_item(c, id);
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
                    } else if (type.kind == STRUCT_TYPE &&
                               record_of(type)->item->node == item->node) {
                        return aggregate(p, n, type, NULL);
                    }
                    const char *head = combine(c->arena, "expected `", type.name, "`, found `");
                    check_error(c, n, combine(c->arena, head, item->name, "`"));
                } else if (item && item->node) {
                    check_error(c, callee, "expected a type");
                }
            }
        }
        c->function->invalid = true;
        patterns_alone(p, n);
        return make_expr(c, n, WILD, (Type){.name = "?"}, NULL);
    } else if (n->kind == N_TRUE || n->kind == N_FALSE || n->kind == N_CHAR || n->kind == N_STR ||
               n->kind == N_UNIT || n->kind == N_INT || n->kind == N_FLOAT ||
               (n->kind == N_UNARY && tag_of(n, R_OP) == V_NEG)) {
        if (p.never) {
            return make_expr(c, n, WILD, type, NULL);
        }
        if (n->kind == N_STR) {
            text_equality(c, n);
            if (type.kind == STR_TYPE) {
                Expr *text = check_string(c, n, type);
                if (text->type.kind != SHARED_REF) {
                    require_type(c, n, type, text->type);
                    return make_expr(c, n, WILD, type, NULL);
                }
                text->type = type;
                return text;
            }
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
static Shape *expand(Arena *arena, const Expr *p, size_t count, size_t index) {
    Shape *fields = NEW(arena, Shape, count);
    for (size_t i = 0; i < count; i++, p = p->next) {
        assert(p);
        const size_t n = combinations(p);
        size_t pick = index % n;
        index /= n;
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
            fields[i].fields = expand(arena, item->first, width, pick);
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
    arm->value.arm.count = (uint32_t)count;
    Shape **rows = (Shape **)NEW(c->arena, Shape *, count);
    arm->value.arm.rows = rows;
    for (size_t i = 0; i < count; i++) {
        rows[i] = expand(c->arena, arm->first, arity, i);
    }
    return true;
}
