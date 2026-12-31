#include "construct.h"
#include "base/arena.h"
#include "call.h"
#include "choose.h"
#include "comptime.h"
#include "expect.h"
#include "expr.h"
#include "inference.h"
#include "loop_frame.h"
#include "reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/traits.h"
#include "sema/resolve/type_read.h"
#include "sema/resolve/warnings.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "variant.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

const char *declared_name(Type type) {
    return record_if_any(type) && named_record(type)->item && !record_of(type)->derived
               ? named_record(type)->item->name
               : type.name;
}
bool check_field_visibility(Checker *c, Type type, const Member *field, Span at,
                            FieldAccess access) {
    const Module *owner = named_record(type)->item->module;
    const Module *from = c->module;
    const Function *body = c->function;
    if (body && body->default_of && same_type(type, body->owner)) {
        from = body->default_of->module;
    }
    if (!visible_from(from, owner, field->declaration)) {
        Syntax *s = c->syntax;
        const Tag visible = tag_of(field->declaration, R_VISIBILITY);
        const char *prefix = access == WRITTEN_FIELD ? "`" : "the field `";
        diagnose(s, (Problem){.span = at,
                              .text = combine(s->arena, prefix, field->name,
                                              privacy(s->arena, owner, visible)),
                              .note_file = &owner->syntax->file,
                              .note_span = field->at->span,
                              .note = "declared here"});
        return false;
    }
    return true;
}
FoundMember find_member(Checker *c, Type type, const Token *at) {
    const char *name = token_text(c->syntax, at);
    if (is_closure(type)) {
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(c->arena, "a closure has no field `", name, "`")});
        return (FoundMember){0};
    }
    // Which it has is known before each is read.
    if (record_if_any(type) && record_of(type)->invalid_fields &&
        record_of(type)->state != READING) {
        return (FoundMember){0};
    }
    const Member *field = member_of(type, name);
    bool is_seen = field != NULL;
    if (field && field->declaration) {
        note_use(c->module, at, named_record(type)->item->module, field->at, field->name);
        is_seen = check_field_visibility(c, type, field, at->span, WRITTEN_FIELD);
    } else if (!field && type.kind != UNKNOWN) {
        const char *prefix = unbound_number(type)
                                 ? combine(c->arena, type.name, " has no field `", "")
                                 : combine(c->arena, "`", declared_name(type), "` has no field `");
        diagnose(c->syntax,
                 (Problem){.span = at->span, .text = combine(c->arena, prefix, name, "`")});
    }
    return (FoundMember){.member = field, .is_seen = is_seen};
}
const char *field_name(Checker *c, const Node *n) {
    if (n->kind == N_FIELD_VALUE) {
        const Node *id = required(n, R_NAME);
        if (id->kind == N_NAME) {
            return token_text(c->syntax, id->first);
        }
        const Reflected info = read_reflected(c, id);
        if (info.kind == REFLECT_TEXT) {
            return info.part.text;
        }
        if (info.kind != INVALID_REFLECTION) {
            check_error(
                c, id, "a field is named by a name, or by the `name` of a type's field or variant");
        }
        return NULL;
    }
    if (n->kind == N_REST) {
        rest_outside_pattern(c, n);
        return NULL;
    }
    if (n->kind != N_LABELED) {
        check_error(c, n,
                    "each field is written with its name, as `x: 0`, and `x:` is short for `x: x`");
        return NULL;
    }
    return token_text(c->syntax, token_of(n, R_NAME));
}
void duplicate_field(Checker *c, Span at, const char *name) {
    diagnose(c->syntax,
             (Problem){.span = at,
                       .text = combine(c->arena, "the field `", name, "` is written twice")});
}
static int member_order(const void *a, const void *b) {
    const Member *left = a, *right = b;
    const int order = strcmp(left->name, right->name);
    if (order) {
        return order;
    }
    return (left->index > right->index) - (left->index < right->index);
}
// Puts `items` in the order of their names. Whether each is written once.
static bool sort_fields(Checker *c, Member *items, size_t length) {
    qsort(items, length, sizeof(Member), member_order);
    bool is_right = true;
    for (size_t i = 1; i < length; i++) {
        if (!strcmp(items[i - 1].name, items[i].name)) {
            duplicate_field(c, items[i].at->span, items[i].name);
            is_right = false;
        }
    }
    return is_right;
}
// The type of a tuple of `items`: none where that of one is not known.
static Type tuple_of(Arena *arena, Member *items, size_t length) {
    for (size_t i = 0; i < length; i++) {
        if (items[i].type.kind == UNKNOWN) {
            return unknown_type();
        }
    }
    return tuple_type(arena, items, length);
}
Type tuple_type_name(Checker *c, const Node *n) {
    const Node *fields = child(n, R_FIELDS);
    Member *items = NEW(c->arena, Member, node_count(fields));
    size_t length = 0;
    bool is_right = true;
    for (const Node *field = fields; field; field = field->next) {
        const char *name = field_name(c, field);
        if (name) {
            items[length] = (Member){.name = name,
                                     .at = field->first,
                                     .index = length,
                                     .type = read_type(c, required(field, R_VALUE))};
            ++length;
        } else {
            is_right = false;
            if (field->kind == N_COMPTIME) {
                (void)expand_list(c, field, R_FIELDS);
            }
        }
    }
    is_right = sort_fields(c, items, length) && is_right;
    return is_right ? tuple_of(c->arena, items, length) : unknown_type();
}
Expr *tuple_value(Checker *c, const Node *n, Type want) {
    const Node *fields = child(n, R_FIELDS);
    const size_t total = node_count(fields);
    Member *items = NEW(c->arena, Member, total);
    Expr **expressions = (Expr **)NEW(c->arena, Expr *, total);
    size_t length = 0;
    bool is_right = true;
    Expr *value = make_expr(c, n, TUPLE, unknown_type(), NULL);
    Expr **tail = &value->first;
    const bool invalid = c->invalid_hint;
    c->invalid_hint = false;
    for (const Node *field = fields; field; field = field->next) {
        const char *name = field_name(c, field);
        if (!name) {
            is_right = false;
            if (field->kind == N_COMPTIME) {
                (void)expand_list(c, field, R_FIELDS);
            } else if (field->kind != N_REST) {
                check_aside(c, field, unknown_type(), INVALID_HINT);
            }
            continue;
        }
        const Member *hint = want.kind == TUPLE_TYPE ? member_of(want, name) : NULL;
        Expr *item = check_expr(c, required(field, R_VALUE), hint ? hint->type : unknown_type());
        // A `Never` fits the type that is stated.
        const bool fits = hint && item->type.kind == NEVER &&
                          resolve_type(c->arena, hint->type).kind != INFER_TYPE;
        const bool stated = hint && (fits || unresolved_projection(item->type));
        items[length] = (Member){.name = name,
                                 .at = field->first,
                                 .index = length,
                                 .type = stated ? hint->type : item->type};
        expressions[length++] = item;
        *tail = item;
        tail = &item->next;
    }
    c->invalid_hint = invalid;
    if (!sort_fields(c, items, length) || !is_right) {
        // It is no value that anything else can be wrong with.
        return make_expr(c, n, BLOCK, unknown_type(), value->first);
    }
    for (size_t i = 0; i < length; i++) {
        expressions[items[i].index]->label = &items[i];
    }
    value->type = tuple_of(c->arena, items, length);
    return value;
}
bool known_fields(Checker *c, const Node *at, Type type) {
    const Record *record = whole_record(type);
    if (!record || !record->derived || record->invalid_fields) {
        return true;
    }
    if (depends_on_arguments(type)) {
        check_error(c, at,
                    combine(c->arena, "which fields `", type.name,
                            "` has is known once each of its arguments is"));
        return false;
    }
    return true;
}
void self_is_no_struct(Checker *c, const Node *at, Type self) {
    check_error(c, at,
                combine(c->arena, "`Self` is `", self.name,
                        "` here, and names a struct or an enum alone where a value is: the type is "
                        "written itself"));
}
// The value at `n` that is told of, with what is written in its parentheses.
static Expr *wrong_value(Checker *c, const Node *n) {
    return n->kind == N_CALL ? failed_call(c, n) : make_expr(c, n, LITERAL, unknown_type(), NULL);
}
Expr *construct(Checker *c, const Node *n, Constructor ctor, Type want) {
    Type type = ctor.type;
    const Variant *variant = ctor.variant;
    const ExprKind kind = variant ? VARIANT : type.kind == TUPLE_TYPE ? TUPLE : STRUCT;
    Expr *value = make_expr(c, n, kind, type, NULL);
    value->value.variant = variant;
    const Record *record = whole_record(type);
    if (!record) {
        if (type.kind != UNKNOWN) {
            self_is_no_struct(c, ctor.base, type);
        }
        return wrong_value(c, n);
    }
    const Node *callee = ctor.base;
    const size_t start = variant ? variant->start : 0;
    Generics g = fresh_arguments(c->arena, record->generics);
    const Node *at = !variant && n->kind == N_CALL ? n : callee;
    // A tuple is of no declaration.
    const Item *declared = record->item;
    if (!read_arguments(c, at, declared ? declared->name : type.name, g, 0, g.count)) {
        return wrong_value(c, n);
    }
    // A marker with no fields may still state the arguments of its type, `@Of<u8>`.
    const Node *written = n->kind == N_GENERIC ? NULL : child(n, R_ARGS);
    for (const Node *arg = written; arg; arg = arg->next) {
        // How many fields a block writes is not known where it stands, so it names each.
        if (arg->kind == N_COMPTIME) {
            ctor.fields = REFLECTED_FIELDS;
        }
    }
    if (ctor.fields == DECLARED_FIELDS && variant && variant->count == 1 && !arguments(c, n, 1)) {
        value->type = unknown_type();
        value->first = failed_call(c, n)->first;
        return value;
    }
    if (!declared || record != declared->value.record ||
        (callee->kind == N_NAME && equals(spelling(c->syntax, callee->first), "Self"))) {
        g = record->generics;
    }
    if (declared && record->derived && !record->invalid_fields) {
        infer(g, type, want);
        if (!inferred(g)) {
            check_error(c, n,
                        combine(c->arena, "which fields `",
                                instance_name(c->arena, declared->name, g),
                                "` has is known once each of its arguments is"));
            return wrong_value(c, n);
        }
        type = record_instance(c->arena, declared->value.record, g);
        value->type = type;
        record = whole_record(type);
        if (!known_fields(c, n, type)) {
            return wrong_value(c, n);
        }
    }
    if (!known_fields_of(record) && !variant) {
        for (const Node *arg = record->derived ? NULL : written; arg; arg = arg->next) {
            if (arg->kind != N_COMPTIME && arg->kind != N_LABELED && arg->kind != N_FIELD_VALUE &&
                arg->kind != N_REST) {
                (void)field_name(c, arg);
            }
        }
        return failed_call(c, n);
    }
    ctor.type = type;
    const size_t length = variant ? variant->count : record->count;
    const Turn *saved = c->turn;
    Binding *bindings = c->bindings;
    const UnrolledList fields = expand_list(c, written, R_FIELDS);
    want = resolve_type(c->arena, want);
    // In a closure whose error nothing states yet, `fail` returns none.
    if (n == c->returned_call && ctor.fields == DECLARED_FIELDS && variant && variant->index == 1 &&
        is_lang(want, LI_RESULT) && !record_of(want)->members[1].type.open &&
        is_lang(type, LI_RESULT)) {
        check_error(c, n, "an error is returned by `fail`, as `fail e` in place of `Err(e)`");
    }
    // What its place states of its type, each field is held to.
    infer(g, type, want);
    bool broken = !known_fields_of(record);
    // A variant of no fields has its arguments stated by none.
    for (size_t i = 0; length && i < record->count && !broken; ++i) {
        broken = record->members[i].type.kind == UNKNOWN;
    }
    if (!inferred(g) && c->function) {
        (void)infer_missing(c, n, g);
        infer_stated(c, n, g, false);
    }
    size_t *seen = NEW(c->arena, size_t, length);
    if (length) {
        memset(seen, 0, length * sizeof(*seen));
    }
    Expr **tail = &value->first;
    bool unmet = false;
    bool named = fields.is_whole;
    LoopFrame unrolled = {.kind = UNROLLED, .outer = c->frame};
    for (Expansion it = fields.first; it.node; advance(&it)) {
        enter_item(c, &it);
        c->frame = it.turn == saved ? unrolled.outer : &unrolled;
        const Node *arg = it.node;
        const NamedField written_field = named_field(c, ctor, arg);
        const Member *field = written_field.field;
        const Node *item =
            arg->kind == N_LABELED || arg->kind == N_FIELD_VALUE ? required(arg, R_VALUE) : arg;
        if (!field) {
            named = named && written_field.named;
            if (item->kind != N_REST) {
                check_aside(c, item, unknown_type(), INVALID_HINT);
            }
            continue;
        }
        const Type expected =
            written_field.is_seen ? substitute(c->arena, g, field->type) : unknown_type();
        const Expect usage = expected.kind == UNKNOWN ? INVALID_GIVEN : GIVEN;
        if (seen[field->index - start] && seen[field->index - start] <= it.prefix) {
            duplicate_field(
                c, arg->kind == N_FIELD_VALUE ? span_of(required(arg, R_NAME)) : arg->first->span,
                field->name);
            check_aside(c, item, expected, usage);
            continue;
        }
        if (!it.selected) {
            check_aside(c, item, expected, usage);
            continue;
        }
        seen[field->index - start] = it.prefix + 1;
        *tail = check_as(c, item, expected, usage);
        infer(g, field->type, (*tail)->type);
        infer_stated(c, n, g, false);
        if (!unmet && (open_arguments(g) || !inferred(g)) &&
            !known_bounds_hold(c, n, g, STATING_BOUNDS)) {
            unmet = true;
            abandon_arguments(g);
        }
        (*tail)->label = field;
        tail = &(*tail)->next;
    }
    c->turn = saved;
    c->bindings = bindings;
    c->frame = unrolled.outer;
    bool lacks = false;
    if (named) {
        for (size_t i = 0; i < length; i++) {
            const Member *field = &record->members[start + i];
            if (!seen[i] && !field->fallback) {
                lacks = true;
                check_error(c, n, combine(c->arena, "the field `", field->name, "` is missing"));
            }
        }
    }
    if (broken || lacks) {
        // What is wrong with them, or is left out, may be why nothing states one.
        abandon_arguments(g);
    }
    if (declared && g.count &&
        (inferred(g) || (!broken && !c->invalid_hint && infer_missing(c, n, g)))) {
        infer_stated(c, n, g, true);
        value->type = record_instance(c->arena, declared->value.record, g);
        // One that is not known yet is asked of once it is, in `settle_expr`.
        const Type known = resolve_type(c->arena, value->type);
        if (record_if_any(known)) {
            value->type = known;
        }
        if (!named || (record_if_any(known) && !known.open && !accepts_arguments(c, n, known))) {
            for (const Expr *arg = value->first; arg; arg = arg->next) {
                abandon_inference(arg->type);
            }
            abandon_inference(value->type);
        }
        for (Expr *arg = value->first; arg; arg = arg->next) {
            arg->label = &record_of(value->type)->members[arg->label->index];
        }
    } else if (g.count && broken) {
        value->type = unknown_type();
    }
    if (declared && named && !variant && inferred(g)) {
        const Record *instance = record_of(value->type);
        for (size_t i = 0; i < length; i++) {
            const Member *field = &instance->members[i];
            if (seen[i] || !field->fallback) {
                continue;
            }
            check_field_visibility(c, value->type, field, span_of(n), IMPLICIT_FIELD);
            if (!field->fallback->function) {
                collect_defaults(c->checked, declared->value.record);
            }
            *tail = constant_instance(c, n, field->fallback->function, g);
            (*tail)->label = field;
            tail = &(*tail)->next;
        }
    }
    return value;
}
Expr *constructed_value(Checker *c, const Node *n, Type want) {
    const Node *head = n->kind == N_CALL ? required(n, R_CALLEE) : n;
    const Turn *turn = variant_call(c, n);
    if (turn) {
        const Type owner = turn->value.owner;
        // `()` is the tuple with no fields.
        const bool empty = owner.kind == UNIT;
        Expr *value = construct(c, n,
                                (Constructor){.type = empty ? tuple_type(c->arena, NULL, 0) : owner,
                                              .base = head,
                                              .variant = turn->value.part.variant,
                                              .fields = REFLECTED_FIELDS},
                                want);
        if (empty) {
            value->kind = LITERAL;
            value->type = owner;
        }
        return value;
    }
    const Constructor ctor = constructor(c, n, want, VALUE_CONSTRUCTOR);
    if (ctor.base) {
        return construct(c, n, ctor, want);
    }
    if (head->kind == N_VARIANT_NAME) {
        const char *name =
            combine(c->arena, "`.", token_text(c->syntax, token_of(head, R_NAME)), "`");
        if (want.kind != UNKNOWN) {
            const char *start =
                combine(c->arena, name, " names a variant of an enum, and its place takes ", "");
            check_error(c, head, combine(c->arena, start, type_phrase(c->arena, want), ""));
        } else if (!c->invalid_hint) {
            check_error(c, head,
                        combine(c->arena, "nothing here states the enum of ", name,
                                ": it is written with it, as `Shape.Circle`"));
        }
        return wrong_value(c, n);
    }
    return NULL;
}
