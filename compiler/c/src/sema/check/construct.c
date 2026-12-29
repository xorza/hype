#include "comptime.h"
#include "inference.h"
#include "reflection.h"
#include "sema/resolve/traits.h" // IWYU pragma: keep: the module of an implementation
#include "sema/types/instance.h"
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
const Member *find_member(Checker *c, Type type, const Token *at) {
    const char *name = token_text(c->syntax, at);
    if (is_closure(type)) {
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(c->arena, "a closure has no field `", name, "`")});
        return NULL;
    }
    // Which it has is known before each is read.
    if (record_if_any(type) && record_of(type)->invalid_fields &&
        record_of(type)->state != READING) {
        return NULL;
    }
    const Member *field = member_of(type, name);
    if (field && field->declaration) {
        note_use(c->module, at, named_record(type)->item->module, field->at, field->name);
        check_field_visibility(c, type, field, at->span, WRITTEN_FIELD);
    } else if (!field && type.kind != UNKNOWN) {
        const char *prefix = unbound_number(type)
                                 ? combine(c->arena, type.name, " has no field `", "")
                                 : combine(c->arena, "`", declared_name(type), "` has no field `");
        diagnose(c->syntax,
                 (Problem){.span = at->span, .text = combine(c->arena, prefix, name, "`")});
    }
    return field;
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
Type type_of_tuple(Checker *c, const Node *n, Expr *value, Type want) {
    const Node *fields = child(n, R_FIELDS);
    const size_t total = node_count(fields);
    Member *items = NEW(c->arena, Member, total);
    Expr **expressions = value ? (Expr **)NEW(c->arena, Expr *, total) : NULL;
    size_t length = 0;
    Expr **tail = value ? &value->first : NULL;
    const bool invalid = c->invalid_hint;
    c->invalid_hint = false;
    for (const Node *field = fields; field; field = field->next) {
        const char *name = field_name(c, field);
        if (!name) {
            if (field->kind == N_COMPTIME) {
                (void)expand_list(c, field, R_FIELDS);
            } else if (value && field->kind != N_REST) {
                (void)check_as(c, field, unknown_type(), INVALID_HINT);
            }
            continue;
        }
        Member *m = &items[length];
        *m = (Member){.name = name, .at = field->first, .index = length};
        const Node *element = required(field, R_VALUE);
        if (value) {
            const Member *hint = want.kind == TUPLE_TYPE ? member_of(want, name) : NULL;
            Expr *item = check_expr(c, element, hint ? hint->type : unknown_type());
            expressions[length] = item;
            // A `Never` fits the type that is stated.
            const bool fits = hint && item->type.kind == NEVER &&
                              resolve_type(c->arena, hint->type).kind != INFER_TYPE;
            m->type = hint && (fits || unresolved_projection(item->type)) ? hint->type : item->type;
            *tail = item;
            tail = &item->next;
        } else {
            m->type = read_type(c, element);
        }
        ++length;
    }
    c->invalid_hint = invalid;
    if (!length) {
        return unknown_type();
    }
    qsort(items, length, sizeof(Member), member_order);
    bool valid = total == length;
    for (size_t i = 0; i < length; i++) {
        Member *m = &items[i];
        if (i && !strcmp(items[i - 1].name, m->name)) {
            duplicate_field(c, m->at->span, m->name);
            valid = false;
        }
        if (m->type.kind == UNKNOWN) {
            valid = false;
        }
        if (value) {
            expressions[m->index]->label = m;
        }
    }
    if (!valid) {
        return unknown_type();
    }
    return tuple_type(c->arena, items, length);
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
    if (record->state == READING) {
        diagnose(record->item->module->syntax,
                 (Problem){.span = record->item->at->span,
                           .text = combine(c->arena, "which fields `", type.name,
                                           "` has hangs on its own fields")});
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
Expr *construct(Checker *c, const Node *n, Constructor ctor, Type want) {
    Type type = ctor.type;
    const Variant *variant = ctor.variant;
    Expr *value = make_expr(c, n, variant ? VARIANT : STRUCT, type, NULL);
    value->value.variant = variant;
    const Record *record = whole_record(type);
    if (!record) {
        if (type.kind != UNKNOWN) {
            self_is_no_struct(c, ctor.base, type);
            value->type = unknown_type();
        }
        return n->kind == N_CALL ? failed_call(c, n) : value;
    }
    const Node *callee = ctor.base;
    const size_t start = variant ? variant->start : 0;
    Generics g = fresh_arguments(c->arena, record->generics);
    const Node *at = !variant && n->kind == N_CALL ? n : callee;
    if (!read_arguments(c, at, record->item->name, g, 0, g.count)) {
        value->type = unknown_type();
        return n->kind == N_CALL ? failed_call(c, n) : value;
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
        return failed_call(c, n);
    }
    if (record != record->item->value.record || callee->kind == N_VARIANT_NAME ||
        (callee->kind == N_NAME && equals(spelling(c->syntax, callee->first), "Self"))) {
        g = record->generics;
    }
    if (record->derived) {
        infer(g, type, want);
        if (!inferred(g)) {
            check_error(c, n,
                        combine(c->arena, "which fields `",
                                instance_name(c->arena, record->item->name, g),
                                "` has is known once each of its arguments is"));
            value->type = unknown_type();
            return value;
        }
        type = record_instance(c->arena, record->item->value.record, g);
        value->type = type;
        record = whole_record(type);
        if (!known_fields(c, n, type)) {
            value->type = unknown_type();
            return value;
        }
    }
    if (!known_fields_of(record) && !variant) {
        for (const Node *arg = written; arg; arg = arg->next) {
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
    const size_t before_fields = c->syntax->error_count;
    const Expansion fields = expand_list(c, written, R_FIELDS);
    if (!c->function || c->invalid_hint) {
        infer(g, type, want);
    }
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
    bool named = before_fields == c->syntax->error_count;
    LoopFrame unrolled = {.kind = UNROLLED, .outer = c->frame};
    for (Expansion it = fields; it.node; advance(&it)) {
        c->turn = it.turn;
        c->frame = it.turn == saved ? unrolled.outer : &unrolled;
        const Node *arg = it.node;
        const NamedField written_field = named_field(c, ctor, arg);
        const Member *field = written_field.field;
        const Node *item =
            arg->kind == N_LABELED || arg->kind == N_FIELD_VALUE ? required(arg, R_VALUE) : arg;
        if (!field) {
            named = named && written_field.named;
            if (item->kind != N_REST) {
                (void)check_as(c, item, unknown_type(), INVALID_HINT);
            }
            continue;
        }
        const Type expected = substitute(c->arena, g, field->type);
        const Expect usage = expected.kind == UNKNOWN ? INVALID_GIVEN : GIVEN;
        if (seen[field->index - start] && seen[field->index - start] <= it.prefix) {
            duplicate_field(
                c, arg->kind == N_FIELD_VALUE ? span_of(required(arg, R_NAME)) : arg->first->span,
                field->name);
            (void)check_as(c, item, expected, usage);
            continue;
        }
        if (!it.selected) {
            (void)check_as(c, item, expected, usage);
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
    if (g.count && (inferred(g) || (!broken && !c->invalid_hint && infer_missing(c, n, g)))) {
        infer_stated(c, n, g, true);
        value->type = record_instance(c->arena, record->item->value.record, g);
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
    if (named && !variant && inferred(g)) {
        const Record *instance = record_of(value->type);
        for (size_t i = 0; i < length; i++) {
            const Member *field = &instance->members[i];
            if (seen[i] || !field->fallback) {
                continue;
            }
            check_field_visibility(c, value->type, field, span_of(n), IMPLICIT_FIELD);
            if (!field->fallback->function) {
                collect_defaults(c->checked, record->item->value.record);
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
    if (head->kind == N_VARIANT_NAME) {
        check_error(c, head,
                    combine(c->arena, "`.", token_text(c->syntax, token_of(head, R_NAME)),
                            "` leaves out the enum, as a pattern alone may: a value is written "
                            "with it, as `Shape.Circle`"));
        return make_expr(c, n, VARIANT, unknown_type(), NULL);
    }
    const Turn *turn = variant_call(c, n);
    if (turn) {
        return construct(c, n,
                         (Constructor){.type = turn->value.owner,
                                       .base = head,
                                       .variant = turn->value.part.variant,
                                       .fields = REFLECTED_FIELDS},
                         want);
    }
    const Constructor ctor = constructor(c, n, want, VALUE_CONSTRUCTOR);
    if (ctor.base) {
        return construct(c, n, ctor, want);
    }
    return NULL;
}
