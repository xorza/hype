#include "comptime.h"
#include "inference.h"
#include "names.h"
#include "reflection.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    Checker *c;
    const Binding *outer;
    // The names that the first side of `|` binds, in a later one.
    const Binding *first_side;
    TypeKind via;
    const Expr *source;
    enum { NO_ALTERNATIVE, FIRST_SIDE, LATER_SIDE } side;
    bool never;
    Expr *payload;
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
                                  .note_file = &module->syntax->file,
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
    check_binding_name(c->syntax, b);
    if (b->invalid_name || shadows_constant(c, b)) {
        c->bindings = b->outer;
        c->function->invalid = true;
        return NULL;
    }
    if (b->name[0] >= 'A' && b->name[0] <= 'Z') {
        const char *start =
            combine(c->arena, "a pattern binds `", b->name, "` to any value: a variant is `.");
        diagnose(c->syntax, (Problem){.span = b->at->span,
                                      .text = combine(
                                          c->arena, start, b->name,
                                          "`, and a name for a value starts with a small letter")});
        c->function->invalid = true;
    }
    return b;
}
static Expr *bound(Pattern p, const Node *n, Type type) {
    Checker *c = p.c;
    const Type held = p.via == UNKNOWN ? type : reference_to(c->arena, p.via, type);
    Binding *b = p.payload ? bind_local(c, n, held) : pattern_binding(c, n, held);
    if (!b) {
        return make_expr(c, n, WILD, unknown_type(), NULL);
    }
    if (p.payload) {
        b->payload = p.payload;
        (void)shadows_constant(c, b);
    }
    const Binding *old = find(b->outer, p.outer, b->name);
    if (old) {
        const bool earlier = old->at->span.start < b->at->span.start;
        redeclared(c->syntax, earlier ? b->at : old->at, b->name, earlier ? old->at : b->at);
    } else if (p.payload) {
        check_binding_name(c->syntax, b);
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
    if (p.via != UNKNOWN && b->mutable && type.kind != UNKNOWN) {
        diagnose(
            c->syntax,
            (Problem){.span = b->at->span,
                      .text = combine(c->arena, "the pattern binds this name as a `", held.name,
                                      "` to a part of what it matches, and takes no `mut` there")});
    }
    // One named as a variant was to be one, and says of no other arm that it is never reached.
    const bool named_as_type = !p.payload && b->name[0] >= 'A' && b->name[0] <= 'Z';
    Expr *e = make_expr(c, n, BOUND, named_as_type ? unknown_type() : type, NULL);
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
            if (b->type.kind == UNKNOWN) {
                return;
            }
            check_error(p.c, e->node,
                        combine(p.c->arena, "this side of `|` binds `", b->name,
                                "`, and the first does not"));
            p.c->function->invalid = true;
            return;
        }
        if (other->mutable != b->mutable) {
            diagnose(p.c->syntax, (Problem){.span = b->at->span,
                                            .text = combine(p.c->arena, "the sides of `|` bind `",
                                                            b->name, "` as `mut` and not")});
        }
        if (other->type.kind == NEVER) {
            // No value comes by the sides before, so this one says what the name is.
            other->type = b->type;
        } else {
            (void)require_type(p.c, e->node, other->type, b->type);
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
        e->type = unknown_type();
    }
    p.side = LATER_SIDE;
    Binding *first = c->bindings, *after = c->history;
    p.first_side = first;
    Expr **tail = &e->first->next;
    for (size_t i = 1; i < count; i++) {
        c->history = history;
        c->bindings = outer;
        before = c->syntax->error_count;
        *tail = read_pattern(p, arms[i], type);
        if (before != c->syntax->error_count || (*tail)->type.kind == UNKNOWN) {
            e->type = unknown_type();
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
static const Item *pattern_item(Pattern p, const Node *id) {
    Checker *c = p.c;
    const Node *base = id->kind == N_FIELD ? required(id, R_BASE) : id;
    const Node *head = base->kind == N_GENERIC ? required(base, R_BASE) : base;
    const char *name = token_text(c->syntax, head->first);
    if (id->kind == N_FIELD &&
        (local_binding(c, name) || (p.first_side && find(p.first_side, p.outer, name)))) {
        check_error(c, base, "expected a type");
        return NULL;
    }
    const Item *item = item_named(c->module, name);
    if (head->kind == N_NAME && id->kind == N_FIELD && item && item->node &&
        item->node->kind == N_FILE) {
        return lookup_item(c->module, id);
    }
    if (head->kind != N_NAME &&
        (head->kind != N_FIELD || !item || !item->node || item->node->kind != N_FILE)) {
        check_error(c, base, "expected a type");
        return NULL;
    }
    const bool of_impl = !strcmp(name, "Self");
    if (primitive(name).kind != UNKNOWN || of_impl || !strcmp(name, "Array") ||
        parameter_named(c->generics, name)) {
        if (!of_impl || type_expression(c, base).kind != UNKNOWN) {
            check_error(c, base, "expected a type");
        }
        return NULL;
    }
    const Item *declared = lookup_item(c->module, head);
    if (id->kind != N_FIELD || !declared || !declared->node) {
        return declared;
    }
    if (!type_name(declared) || named_owner(c, declared, base).kind != UNKNOWN) {
        check_error(c, base, "expected a type");
    }
    return NULL;
}
static Expr *patterns_alone(Pattern p, const Node *n) {
    const Type error = {.name = "?"};
    p.via = UNKNOWN;
    Expr *recovery = make_expr(p.c, n, WILD, error, NULL);
    Expr **tail = &recovery->first;
    for (const Node *a = child(n, n->kind == N_TUPLE ? R_FIELDS : R_ARGS); a; a = a->next) {
        if (a->kind != N_REST) {
            *tail = read_pattern(p, a->kind == N_LABELED ? required(a, R_VALUE) : a, error);
            tail = &(*tail)->next;
        }
    }
    return recovery;
}
// The parts of `variant`, a pattern, as those of a `Never` value, which is of no variant.
static Expr *parts_alone(Checker *c, const Expr *variant) {
    Expr *parts = make_expr(c, variant->node, STRUCT, primitive("Never"), NULL);
    Expr **tail = &parts->first;
    for (const Expr *part = variant->first; part; part = part->next) {
        Expr *copy = make_expr(c, part->node, part->kind, part->type, NULL);
        copy->value = part->value;
        *tail = copy;
        tail = &copy->next;
    }
    return parts;
}
static Expr *aggregate(Pattern p, const Node *n, Type type, const Variant *variant) {
    Checker *c = p.c;
    const Record *record = record_of(type);
    if (!variant && !known_fields_of(record)) {
        c->function->invalid = true;
        return patterns_alone(p, n);
    }
    const size_t count = variant ? variant->count : record->count;
    const size_t start = variant ? variant->start : 0;
    const Type matched = p.never ? primitive("Never") : type;
    Expr **patterns = (Expr **)NEW(c->arena, Expr *, count);
    for (size_t i = 0; i < count; i++) {
        patterns[i] = NULL;
    }
    const Node *fields = child(n, type.kind == TUPLE_TYPE ? R_FIELDS : R_ARGS);
    const Node *rest = NULL;
    bool labeled = true;
    // Whether the fields are as the type has them, each once.
    bool whole = true;
    for (const Node *field = fields; field; field = field->next) {
        if (field->kind == N_REST) {
            if (field->next) {
                whole = false;
                check_error(c, field, "`..` stands last, after the fields the pattern names");
            }
            rest = field;
            continue;
        }
        const NamedField found =
            named_field(c, (Constructor){.type = type, .variant = variant}, field);
        const Member *m = found.field;
        if (!m) {
            whole = false;
            if (field->kind == N_COMPTIME) {
                check_error(c, field, "expected a pattern");
            } else {
                const Node *value = field->kind == N_LABELED ? required(field, R_VALUE) : field;
                (void)read_pattern(p, value, unknown_type());
            }
            labeled = labeled && found.named;
            continue;
        }
        const Node *value = field->kind == N_LABELED ? required(field, R_VALUE) : field;
        const Type held = p.never ? matched : resolve_type(c->arena, m->type);
        Expr *binding = read_pattern(p, value, held);
        if (patterns[m->index - start]) {
            const Token *label = field->kind == N_LABELED ? token_of(field, R_NAME) : field->first;
            duplicate_field(c, label->span, m->name);
            whole = false;
        }
        patterns[m->index - start] = binding;
    }
    const bool foreign =
        type.kind == STRUCT_TYPE && record->item->module->scope->package != c->function->package;
    if (!rest && foreign) {
        whole = false;
        check_error(
            c, n,
            combine(
                c->arena, "`", named_record(type)->item->name,
                "` is of another package, which may give it a field: its pattern ends in `..`"));
    }
    const bool complete = rest || !labeled || foreign;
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
        Expr *binding = patterns[i];
        if (!binding && !complete) {
            whole = false;
            check_error(c, n, combine(c->arena, "the field `", m->name, "` is missing"));
        }
        if (!binding && rest_visible) {
            rest_visible = check_field_visibility(c, type, m, span_of(rest), IMPLICIT_FIELD);
            whole = whole && rest_visible;
        }
        const Type field_type = p.never ? matched : m->type;
        *tail = binding ? binding : make_expr(c, rest ? rest : n, WILD, field_type, NULL);
        (*tail)->label = p.never ? NULL : m;
        tail = &(*tail)->next;
    }
    if (!whole) {
        out->type = unknown_type();
    }
    return out;
}
static Expr *named_pattern(Pattern p, const Node *n, Type type, Constructor ctor) {
    Checker *c = p.c;
    const Record *record = record_of(ctor.type);
    Record *master = record->item->value.record;
    if (record == master && ctor.base->kind != N_GENERIC && record_if_any(type) &&
        named_record(type)->item == record->item) {
        return aggregate(p, n, type, ctor.variant);
    }
    Type named = ctor.type;
    if (record == master && (master->generics.count || ctor.base->kind == N_GENERIC)) {
        named = infer_instance(c, n, master);
        if (named.kind == UNKNOWN) {
            return patterns_alone(p, n);
        }
    }
    const bool matches = type.kind == NEVER || equate(c->arena, type, named);
    if (type.kind == NEVER || !matches || holds_error(type, 0)) {
        if (!matches && type.kind != UNKNOWN) {
            type_mismatch(c, n, type, named);
        }
        // Only the type being matched can supply the omitted arguments.
        abandon_inference(named);
    } else {
        named = resolve_type(c->arena, named);
    }
    Expr *fields = aggregate(p, n, named, ctor.variant);
    if (!matches || type.kind == UNKNOWN) {
        fields->type = unknown_type();
    }
    return fields;
}
static bool is_pattern(const Node *n) {
    switch (n->kind) {
    case N_NAME:
    case N_MUT_BIND:
    case N_WILDCARD:
    case N_CALL:
    case N_FIELD:
    case N_VARIANT_NAME:
    case N_TUPLE:
    case N_UNIT:
    case N_TRUE:
    case N_FALSE:
    case N_CHAR:
    case N_STR:
    case N_INT:
    case N_FLOAT:
        return true;
    case N_UNARY: {
        const Node *operand = required(n, R_OPERAND);
        return tag_of(n, R_OP) == V_NEG && (operand->kind == N_INT || operand->kind == N_FLOAT);
    }
    default:
        return false;
    }
}
static Expr *read_pattern(Pattern p, const Node *n, Type type) {
    Checker *c = p.c;
    if (n->kind == N_PAREN) {
        return read_pattern(p, required(n, R_INNER), type);
    }
    if (either(n)) {
        return alternatives(p, n, type);
    }
    if (!is_pattern(n)) {
        check_error(c, n, "expected a pattern");
        c->function->invalid = true;
        return make_expr(c, n, WILD, unknown_type(), NULL);
    }
    const bool implicit =
        n->kind == N_NAME && implicit_variant(spelling(c->syntax, n->first)) != LI_NONE;
    const Turn *turn = variant_call(c, n);
    if (type.kind == UNKNOWN) {
        c->function->invalid = true;
    }
    if (n->kind == N_WILDCARD) {
        return make_expr(c, n, WILD, type, NULL);
    }
    if ((n->kind == N_NAME && !implicit) || n->kind == N_MUT_BIND) {
        return bound(p, n, type);
    }
    if (type.kind == UNKNOWN && !turn && !implicit && n->kind != N_CALL && n->kind != N_FIELD) {
        return patterns_alone(p, n);
    }
    if (n->kind == N_FIELD) {
        const Item *item = qualified_constant(c, n);
        if (item) {
            constant_pattern(c, span_of(n), item->module, token_of(item->node, R_NAME)->span);
            return make_expr(c, n, WILD, unknown_type(), NULL);
        }
    }
    // Only these say nothing of the type they match. That of a literal is the one it matches, as an
    // argument's is what its parameter takes.
    const Node *callee = n->kind == N_CALL ? required(n, R_CALLEE) : n;
    const bool of_variant = callee->kind == N_VARIANT_NAME;
    const bool stated = n->kind == N_INT || n->kind == N_FLOAT || n->kind == N_UNARY ||
                        n->kind == N_CHAR || n->kind == N_TRUE || n->kind == N_FALSE;
    if (!stated && (type.kind != INFER_TYPE || of_variant || n->kind == N_TUPLE) &&
        !known_for(c, type, LI_NONE, of_variant ? callee : n)) {
        return make_expr(c, n, WILD, unknown_type(), NULL);
    }
    if (reference(type)) {
        if (p.via != SHARED_REF) {
            p.via = type.kind;
        }
        return make_expr(c, n, DEREF, type, read_pattern(p, n, *element_of(type)));
    }
    if (turn) {
        ++c->variant_patterns;
        const Variant *v = turn->value.part.variant;
        const Node *pat = child(n, R_ARGS);
        if (!pat || pat->next ||
            (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE) ||
            (pat->kind != N_NAME && pat->kind != N_MUT_BIND && pat->kind != N_WILDCARD)) {
            check_error(
                c, n, "the pattern of a loop's variant takes one name for all it holds, as `v(a)`");
            return patterns_alone(p, n);
        }
        if (p.side != NO_ALTERNATIVE && pat->kind != N_WILDCARD) {
            const Token *at = pat->kind == N_NAME ? pat->first : token_of(pat, R_NAME);
            const char *name = token_text(c->syntax, at);
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = combine(c->arena, "`", name,
                                               "` stands for all that one variant holds, and the "
                                               "sides of `|` bind the same names")});
            return make_expr(c, n, WILD, type, NULL);
        }
        // No value of `Never` is made, so its parts are of `Never` too.
        const bool never = type.kind == NEVER;
        if (!never) {
            (void)require_type(c, n, type, turn->value.owner);
        }
        const Type owner = turn->value.owner;
        Expr *e = make_expr(c, n, VARIANT, owner, NULL);
        e->value.variant = v;
        Expr **tail = &e->first;
        if (!v->count && pat->kind != N_WILDCARD) {
            Binding *name = bind_local(c, pat, unit_type());
            (void)shadows_constant(c, name);
            check_binding_name(c->syntax, name);
            name->payload = e;
        }
        for (size_t i = 0; i < v->count; ++i) {
            const Member *field = &record_of(owner)->members[v->start + i];
            Pattern part = p;
            if (i) {
                part.outer = c->bindings;
            }
            part.payload = e;
            Expr *value = read_pattern(part, pat, never ? type : field->type);
            value->label = field;
            *tail = value;
            tail = &value->next;
        }
        return never ? parts_alone(c, e) : e;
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
    if (n->kind == N_UNIT) {
        if (!require_type(c, n, type, unit_type())) {
            return make_expr(c, n, WILD, unknown_type(), NULL);
        }
        return make_expr(c, n, STRUCT, unit_type(), NULL);
    }
    if (n->kind == N_TUPLE) {
        if (type.kind == TUPLE_TYPE) {
            return aggregate(p, n, type, NULL);
        }
        check_error(c, n,
                    combine(c->arena, type_phrase(c->arena, type),
                            " is no tuple, and this pattern matches one", ""));
        return read_pattern(p, n, unknown_type());
    }
    if (implicit || n->kind == N_CALL || n->kind == N_FIELD || n->kind == N_VARIANT_NAME) {
        const Constructor ctor = constructor(c, n, type, PATTERN_CONSTRUCTOR);
        if (ctor.variant) {
            return named_pattern(p, n, type, ctor);
        }
        if (!ctor.base) {
            if (of_variant) {
                if (type.kind == UNKNOWN) {
                    return patterns_alone(p, n);
                }
                check_error(c, callee,
                            combine(c->arena, "this names a variant of what is matched, which is ",
                                    type_phrase(c->arena, type), ", and no enum"));
            } else {
                const Node *id = callee->kind == N_GENERIC ? required(callee, R_BASE) : callee;
                if (id != callee && names_variant(c, id)) {
                    check_error(c, callee, "this takes no generic arguments");
                    c->function->invalid = true;
                    return patterns_alone(p, n);
                }
                const Item *item = pattern_item(p, id);
                const bool renamed = type_name(item);
                if (renamed || (item && item->node && item->node->kind == N_STRUCT)) {
                    const Type named =
                        renamed ? named_owner(c, item, callee) : declared_type(c, item);
                    if (named.kind != STRUCT_TYPE) {
                        if (named.kind != UNKNOWN) {
                            check_error(c, callee, "expected a type");
                        }
                    } else if (n->kind != N_CALL) {
                        check_error(c, n,
                                    combine(c->arena, "`", named_record(named)->item->name,
                                            "` is a struct, written with its fields in `()`"));
                    } else {
                        return named_pattern(p, n, type,
                                             (Constructor){.type = named, .base = callee});
                    }
                } else if (item && item->node) {
                    check_error(c, callee, "expected a type");
                }
            }
        }
        c->function->invalid = true;
        return patterns_alone(p, n);
    }
    if (p.never) {
        return make_expr(c, n, WILD, type, NULL);
    }
    if (n->kind == N_STR && type.kind == STR_TYPE) {
        text_equality(c, n);
        Expr *text = check_string(c, n, type);
        if (text->type.kind != SHARED_REF) {
            require_type(c, n, type, text->type);
            return make_expr(c, n, WILD, type, NULL);
        }
        text->type = type;
        return text;
    }
    const size_t before = c->syntax->error_count;
    Expr *value = check_as(c, n, type, GIVEN);
    if (before != c->syntax->error_count) {
        // What is matched is told of here, and not again where nothing states its type.
        abandon_inference(type);
    }
    return value;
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
           pattern->kind == N_TUPLE || pattern->kind == N_UNIT ||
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
    Pattern p = {.c = c, .outer = outer, .source = value};
    return read_pattern(p, pat, value->type);
}
void check_parts(Checker *c, const Expr *pattern, const Expr *value) {
    // What one of another type binds is no part of the value, and what is behind a reference is
    // lent.
    if (is_place(value) && value->type.kind != UNKNOWN && pattern->type.kind != UNKNOWN &&
        pattern->kind != DEREF) {
        if (pattern->kind == BOUND) {
            const Binding *b = pattern->value.binding;
            const Token *at = pattern->node->kind == N_MUT_BIND ? token_of(pattern->node, R_NAME)
                                                                : pattern->node->first;
            // A later side of `|` binds the name of the first.
            if (b->at == at && !copyable(pattern->type)) {
                check_error(c, pattern->node,
                            behind_reference(value)
                                ? "this is behind a reference, and what is not copyable is not "
                                  "moved out of one"
                                : combine(c->arena, "`", pattern->type.name,
                                          "` is not copyable, and is taken out only of a value "
                                          "given with `.move()`"));
            }
        }
        for (const Expr *part = pattern->first; part; part = part->next) {
            check_parts(c, part, value);
        }
    }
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
// The case `index` of patterns side by side: the last one's sides are gone through first. What it
// takes of each `|` goes after `*last`.
static Shape *expand(Arena *arena, const Expr *p, size_t count, size_t index, const Choice *around,
                     Choice **last) {
    Shape *fields = NEW(arena, Shape, count);
    size_t turns = 1;
    const Expr *each = p;
    for (size_t i = 0; i < count; i++, each = each->next) {
        assert(each);
        turns *= combinations(each);
    }
    for (size_t i = 0; i < count; i++, p = p->next) {
        turns /= combinations(p);
        size_t pick = index / turns;
        index %= turns;
        const Expr *item = p;
        const Choice *inside = around;
        while (item->kind == ALTERNATIVE) {
            const Expr *side = item->first;
            for (; side; side = side->next) {
                const size_t width = combinations(side);
                if (pick < width) {
                    break;
                }
                pick -= width;
            }
            if (!side) {
                abort();
            }
            Choice *choice = NEW(arena, Choice, 1);
            *choice = (Choice){.side = side, .of = item, .around = inside};
            (*last)->next = choice;
            *last = choice;
            inside = choice;
            item = side;
        }
        fields[i] = (Shape){.pattern = item};
        if (item->first) {
            size_t width = 0;
            for (const Expr *arg = item->first; arg; arg = arg->next) {
                ++width;
            }
            fields[i].fields = expand(arena, item->first, width, pick, inside, last);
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
    arm->value.arm->count = (uint32_t)count;
    Shape **rows = (Shape **)NEW(c->arena, Shape *, count);
    arm->value.arm->rows = rows;
    arm->value.arm->choices = (const Choice **)NEW(c->arena, const Choice *, count);
    for (size_t i = 0; i < count; i++) {
        Choice head = {0};
        Choice *last = &head;
        rows[i] = expand(c->arena, arm->first, arity, i, NULL, &last);
        arm->value.arm->choices[i] = head.next;
    }
    return true;
}
