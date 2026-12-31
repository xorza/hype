#include "pattern.h"
#include "base/arena.h"
#include "comptime.h"
#include "construct.h"
#include "expect.h"
#include "expr.h"
#include "format.h"
#include "inference.h"
#include "overload.h"
#include "place.h"
#include "reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/names.h"
#include "sema/resolve/path.h"
#include "sema/resolve/record.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/tuple.h"
#include "sema/resolve/type_name.h"
#include "sema/resolve/type_read.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "sema/types/variance.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "variant.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct SideName SideName;
// A name that the first side of a `|` binds, and each later one too.
struct SideName {
    Binding *binding;
    // Where the side that is read binds it, once it does.
    const Token *seen;
    SideName *next;
};
typedef struct Sides Sides;
// A `|` that is read.
struct Sides {
    Sides *outer;
    SideName *names;
    // Whether the first side is read, so each other binds what it did.
    bool are_named;
};
typedef struct {
    Checker *c;
    const Binding *outer;
    Sides *sides;
    TypeKind via;
    bool never;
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
static bool shadows_constant(Checker *c, const Token *at) {
    const char *name = token_text(c->syntax, at);
    const Binding *binding = shadowed_binding(c, at);
    if (binding) {
        if (!binding->constant) {
            return false;
        }
        constant_pattern(c, at->span, c->module, binding->at->span);
        return true;
    }
    const Parameter *param = parameter_named(c->generics, name);
    if (param && param->node && param->node->kind == N_VALUE_PARAM) {
        constant_pattern(c, at->span, c->module, span_of(param->node));
        return true;
    }
    const Item *item = item_named(c->module, name);
    if (item && item->node && item->node->kind == N_COMPTIME_LET && !type_name(item)) {
        constant_pattern(c, at->span, item->module, token_of(item->node, R_NAME)->span);
        return true;
    }
    return false;
}
static const Token *name_token(const Node *n) {
    return n->kind == N_MUT_BIND ? token_of(n, R_NAME) : n->first;
}
// What a name binds of a part of the type `type`: a reference to it behind one.
static Type bound_type(Pattern p, const Node *n, Type type) {
    if (p.via == UNKNOWN || type.kind == UNKNOWN) {
        return type;
    }
    const Type held = reference_to(p.c->arena, p.via, type);
    if (n->kind == N_MUT_BIND) {
        diagnose(
            p.c->syntax,
            (Problem){.span = name_token(n)->span,
                      .text = combine(p.c->arena, "the pattern binds this name as a `", held.name,
                                      "` to a part of what it matches, and takes no `mut` "
                                      "there")});
    }
    return held;
}
// Whether another pattern beside this one binds the name at `at`, which is told of.
static bool bound_beside(Pattern p, const Token *at) {
    const char *name = token_text(p.c->syntax, at);
    const Binding *old = find(p.c->bindings, p.outer, name);
    if (old) {
        const bool earlier = old->at->span.start < at->span.start;
        redeclared(p.c->syntax, earlier ? at : old->at, name, earlier ? old->at : at);
    }
    return old != NULL;
}
// The binding that the first side of a `|` gave the name that `n` binds as one of the type `held`,
// in a side after it. The innermost such `|` decides what the name is. `*fits` is whether it is
// one of them.
static Binding *side_binding(Pattern p, const Node *n, Type held, bool *fits) {
    Checker *c = p.c;
    Sides *sides = p.sides;
    while (sides && !sides->are_named) {
        sides = sides->outer;
    }
    if (!sides) {
        return NULL;
    }
    const Token *at = name_token(n);
    const char *name = token_text(c->syntax, at);
    SideName *first = sides->names;
    while (first && strcmp(first->binding->name, name) != 0) {
        first = first->next;
    }
    *fits = first && !first->seen;
    if (!first) {
        if (held.kind != UNKNOWN) {
            diagnose(c->syntax, (Problem){.span = at->span,
                                          .text = combine(c->arena, "this side of `|` binds `",
                                                          name, "`, and the first does not")});
        }
        return NULL;
    }
    if (first->seen) {
        redeclared(c->syntax, at, name, first->seen);
        return NULL;
    }
    first->seen = at;
    Binding *b = first->binding;
    if (b->mutable != (n->kind == N_MUT_BIND)) {
        diagnose(c->syntax, (Problem){.span = at->span,
                                      .text = combine(c->arena, "the sides of `|` bind `", name,
                                                      "` as `mut` and not")});
    }
    if (b->type.kind == NEVER) {
        // No value comes by the sides before, so this one says what the name is.
        b->type = held;
    } else {
        (void)require_type(c, n, b->type, held);
    }
    return b;
}
static void add_name(Checker *c, Sides *sides, Binding *binding) {
    SideName **tail = &sides->names;
    while (*tail) {
        tail = &(*tail)->next;
    }
    *tail = NEW(c->arena, SideName, 1);
    **tail = (SideName){.binding = binding};
}
static Expr *bound(Pattern p, const Node *n, Type type) {
    Checker *c = p.c;
    const Token *at = name_token(n);
    const char *name = token_text(c->syntax, at);
    if (!check_name(c->syntax, at, name) || shadows_constant(c, at)) {
        c->function->invalid = true;
        return make_expr(c, n, WILD, unknown_type(), NULL);
    }
    const bool named_as_type = name[0] >= 'A' && name[0] <= 'Z';
    if (named_as_type) {
        const char *start =
            combine(c->arena, "a pattern binds `", name, "` to any value: a variant is `.");
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(c->arena, start, name,
                                           "`, and a name for a value starts with a small "
                                           "letter")});
        c->function->invalid = true;
    }
    const Type held = bound_type(p, n, type);
    bool fits = true;
    Binding *b = side_binding(p, n, held, &fits);
    if (!fits) {
        c->function->invalid = true;
        return make_expr(c, n, WILD, unknown_type(), NULL);
    }
    if (!b) {
        (void)bound_beside(p, at);
        b = bind_local(c, n, held);
    }
    if (p.sides && !p.sides->are_named) {
        add_name(c, p.sides, b);
    }
    // One named as a variant was to be one, and says of no other arm that it is never reached.
    Expr *e = make_expr(c, n, BOUND, named_as_type ? unknown_type() : type, NULL);
    e->value.binding = b;
    return e;
}
Binding *pattern_binding(Checker *c, const Node *n, Type type) {
    const Expr *e = bound((Pattern){.c = c, .outer = c->bindings}, n, type);
    return e->kind == BOUND ? e->value.binding : NULL;
}
static bool either(const Node *n) {
    return n->kind == N_BINARY && tag_of(n, R_OP) == V_BIT_OR;
}
static Expr *alternatives(Pattern p, const Node *n, Type type) {
    Sides sides = {.outer = p.sides};
    p.sides = &sides;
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
    Expr *e = make_expr(c, n, ALTERNATIVE, type, NULL);
    Expr **tail = &e->first;
    for (size_t i = 0; i < count; i++) {
        for (SideName *name = sides.names; name; name = name->next) {
            name->seen = NULL;
        }
        *tail = read_pattern(p, arms[i], type);
        if ((*tail)->type.kind == UNKNOWN) {
            e->type = unknown_type();
        }
        for (const SideName *name = sides.are_named ? sides.names : NULL; name; name = name->next) {
            if (!name->seen) {
                check_error(c, arms[i],
                            combine(c->arena, "the first side of `|` binds `", name->binding->name,
                                    "`, and this one does not"));
            }
        }
        sides.are_named = true;
        tail = &(*tail)->next;
    }
    if (sides.outer && !sides.outer->are_named) {
        for (const SideName *name = sides.names; name; name = name->next) {
            add_name(c, sides.outer, name->binding);
        }
    }
    return e;
}
static const Item *pattern_item(Checker *c, const Node *id) {
    const bool is_field = id->kind == N_FIELD;
    const Node *base = is_field ? required(id, R_BASE) : id;
    const Node *head = base->kind == N_GENERIC ? required(base, R_BASE) : base;
    const char *name = token_text(c->syntax, head->first);
    // A value that the body declares hides no type, but what stands before a dot.
    if (is_field && read_path(c, head).kind == PATH_BODY) {
        check_error(c, base, "expected a type");
        return NULL;
    }
    const ItemPath path = read_module_path(c->module, id);
    if (path.module) {
        return item_at_path(c->module, id, path);
    }
    const ItemPath of = read_module_path(c->module, head);
    if (head->kind != N_NAME && !of.module) {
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
    const Item *declared = item_at_path(c->module, head, of);
    if (!is_field || !declared) {
        return declared;
    }
    if (!type_name(declared) || named_owner(c, declared, base).kind != UNKNOWN) {
        check_error(c, base, "expected a type");
    }
    return NULL;
}
static Expr *patterns_alone(Pattern p, const Node *n) {
    const Type error = {.name = "?"};
    if (n->kind == N_INT || n->kind == N_FLOAT || n->kind == N_UNARY) {
        // Its suffix is held to all the same.
        return infer_expression(p.c, n, wrong_place(PLACE));
    }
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
        const Type held = p.never         ? matched
                          : found.is_seen ? resolve_type(c->arena, m->type)
                                          : unknown_type();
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
    bool rest_visible = rest && labeled && type.kind == STRUCT_TYPE;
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
// `v(a)`, where `turn` has `v` stand for a variant: `a` is all that this one holds.
static Expr *payload_pattern(Pattern p, const Node *n, Type type, const Turn *turn) {
    Checker *c = p.c;
    ++c->variant_patterns;
    const Variant *v = turn->value.part.variant;
    const Node *pat = child(n, R_ARGS);
    if (!pat || pat->next ||
        (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE) ||
        (pat->kind != N_NAME && pat->kind != N_MUT_BIND && pat->kind != N_WILDCARD)) {
        check_error(c, n,
                    "the pattern of a loop's variant takes one name for all it holds, as `v(a)`");
        return patterns_alone(p, n);
    }
    const Token *at = pat->kind == N_WILDCARD ? NULL : name_token(pat);
    if (at) {
        if (p.sides) {
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = combine(c->arena, "`", token_text(c->syntax, at),
                                               "` stands for all that one variant holds, and the "
                                               "sides of `|` bind the same names")});
            return make_expr(c, n, WILD, unknown_type(), NULL);
        }
        if (shadows_constant(c, at)) {
            return make_expr(c, n, WILD, unknown_type(), NULL);
        }
        if (!bound_beside(p, at) && !check_name(c->syntax, at, token_text(c->syntax, at))) {
            at = NULL;
        }
    }
    // No value of `Never` is made, so its parts are of `Never` too.
    const bool never = type.kind == NEVER;
    const Type owner = turn->value.owner;
    const bool fits = never || require_type(c, n, type, owner);
    if (!v && !at) {
        // What is not named is passed over, as by `_`: a struct is not taken apart for it.
        return make_expr(c, n, WILD, never ? type : fits ? owner : unknown_type(), NULL);
    }
    const Record *record = whole_record(owner);
    const size_t start = v ? v->start : 0;
    const size_t count = v ? v->count : record ? record->count : 0;
    const ExprKind kind = v ? VARIANT : owner.kind == TUPLE_TYPE ? TUPLE : STRUCT;
    Expr *e = make_expr(c, n, kind, fits ? owner : unknown_type(), NULL);
    e->value.variant = v;
    Expr **tail = &e->first;
    if (!count && at) {
        bind_local(c, pat, unit_type())->payload = e;
    }
    bool seen = true;
    for (size_t i = 0; i < count; ++i) {
        const Member *field = &record->members[start + i];
        if (owner.kind == STRUCT_TYPE && seen) {
            seen = check_field_visibility(c, owner, field, span_of(n), IMPLICIT_FIELD);
        }
        const Type part = never ? type : field->type;
        Expr *value = make_expr(c, pat, at ? BOUND : WILD, part, NULL);
        if (at) {
            value->value.binding = bind_local(c, pat, bound_type(p, pat, part));
            value->value.binding->payload = e;
        }
        value->label = field;
        *tail = value;
        tail = &value->next;
    }
    if (!seen) {
        e->type = unknown_type();
    }
    return never ? parts_alone(c, e) : e;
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
        Expr *of = read_pattern(p, n, *element_of(type));
        // What is wrong inside is so of the whole.
        return make_expr(c, n, DEREF, of->type.kind == UNKNOWN ? unknown_type() : type, of);
    }
    if (turn) {
        return payload_pattern(p, n, type, turn);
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
                const Item *item = pattern_item(c, id);
                const bool renamed = type_name(item);
                if (renamed || (item && item->node->kind == N_STRUCT)) {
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
                } else if (item) {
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
        const bool equal = text_equality(c, n);
        Expr *text = check_string(c, n, type);
        if (text->type.kind != SHARED_REF) {
            require_type(c, n, type, text->type);
        }
        if (!equal || text->type.kind != SHARED_REF) {
            return make_expr(c, n, WILD, unknown_type(), NULL);
        }
        text->type = type;
        return text;
    }
    const size_t before = c->syntax->problems.error_count;
    Expr *value = check_expr(c, n, type);
    if (before != c->syntax->problems.error_count) {
        // What is matched is told of here, and not again where nothing states its type.
        abandon_inference(type);
    }
    return value;
}
static bool reads_as_variant(Checker *c, const Node *pat) {
    if (pat->kind == N_FIELD) {
        return read_path(c, required(pat, R_BASE)).kind != PATH_MODULE;
    }
    return pat->kind == N_VARIANT_NAME ||
           (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE);
}
// Whether a pattern leaves some value out by how it is written: a variant or a literal is in it.
bool partial_pattern(Checker *c, const Node *pat) {
    const Node *parts = NULL;
    switch (pat->kind) {
    case N_INT:
    case N_FLOAT:
    case N_CHAR:
    case N_TRUE:
    case N_FALSE:
    case N_STR:
    case N_UNARY:
        return true;
    case N_NAME:
    case N_VARIANT_NAME:
    case N_FIELD:
        return reads_as_variant(c, pat);
    case N_BINARY:
        return tag_of(pat, R_OP) == V_BIT_OR && (partial_pattern(c, required(pat, R_LHS)) ||
                                                 partial_pattern(c, required(pat, R_RHS)));
    case N_LABELED:
        return partial_pattern(c, required(pat, R_VALUE));
    case N_TUPLE:
        parts = child(pat, R_FIELDS);
        break;
    case N_CALL:
        if (reads_as_variant(c, required(pat, R_CALLEE)) || variant_call(c, pat)) {
            return true;
        }
        parts = child(pat, R_ARGS);
        break;
    default:
        break;
    }
    for (; parts; parts = parts->next) {
        if (partial_pattern(c, parts)) {
            return true;
        }
    }
    return false;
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
    const Turn *turn = variant_call(c, pattern);
    if (turn && !turn->value.part.variant) {
        // `v(_)` of a struct is `_`.
        const Node *of = child(pattern, R_ARGS);
        return !of || of->next || of->kind != N_WILDCARD;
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
    if (reach_of(c, value).kind == OWNED && must_close(value->type)) {
        return given(c, value, value->type, RETURNED);
    }
    return value;
}
Expr *check_pattern(Checker *c, const Node *pat, Type type, const Binding *outer) {
    return read_pattern((Pattern){.c = c, .outer = outer}, pat, type);
}
void check_parts(Checker *c, const Expr *pattern, const Expr *value) {
    // What one of another type binds is no part of the value, and what is behind a reference is
    // lent.
    if (is_place(value) && value->type.kind != UNKNOWN && pattern->type.kind != UNKNOWN &&
        pattern->kind != DEREF) {
        if (pattern->kind == BOUND) {
            const Binding *b = pattern->value.binding;
            // A later side of `|` binds the name of the first.
            if (b->at == name_token(pattern->node) && !copyable(b->type)) {
                refuse_bound(c, b->at->span, b->type, reach_of(c, value));
            }
        }
        for (const Expr *part = pattern->first; part; part = part->next) {
            check_parts(c, part, value);
        }
    }
}
static const Expr *lent_mut(const Expr *pattern) {
    if (pattern->kind == BOUND) {
        const bool lends = binds_loan(pattern) && pattern->value.binding->type.kind == MUT_REF;
        return lends ? pattern : NULL;
    }
    for (const Expr *part = pattern->first; part; part = part->next) {
        const Expr *found = lent_mut(part);
        if (found) {
            return found;
        }
    }
    return NULL;
}
bool lends_part(Checker *c, const Expr *pattern, Expr *value) {
    const Expr *lent = pattern->type.kind == UNKNOWN ? NULL : lent_mut(pattern);
    if (lent) {
        lent_through(c, value, lent->node);
    }
    return lent != NULL;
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
