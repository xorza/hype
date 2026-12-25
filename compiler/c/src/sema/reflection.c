#include "reflection.h"
#include "traits.h"
#include <string.h>

static const Type unknown = {.name = "?"};
static const Type unit = {.kind = UNIT, .name = "()"};
static bool ident(Checker *c, const Node *n, const char *name) {
    return n->kind == N_NAME && equals(spelling(c->syntax, n->first), name);
}
static bool parameter(Checker *c, const Node *n) {
    if (n->kind != N_NAME) {
        return false;
    }
    if (ident(c, n, "Self")) {
        return true;
    }
    for (size_t i = 0; i < c->generics.count; ++i) {
        if (ident(c, n, c->generics.params[i]->name)) {
            return true;
        }
    }
    return false;
}
static bool names_parameter(Checker *c, const Node *n) {
    if (!n) {
        return false;
    }
    for (const Token *t = n->first; t <= n->last; ++t) {
        const Text word = spelling(c->syntax, t);
        if (c->function->owner.name && equals(word, "Self")) {
            return true;
        }
        for (size_t i = 0; i < c->generics.count; i++) {
            if (equals(word, c->generics.params[i]->name)) {
                return true;
            }
        }
    }
    return false;
}
static bool chooses_instance(Checker *c, const Node *inner) {
    if (inner->kind == N_FOR) {
        return names_parameter(c, required(inner, R_ITERABLE));
    }
    if (inner->kind == N_MATCH) {
        for (const Node *s = child(inner, R_SCRUTINEES); s; s = s->next) {
            if (names_parameter(c, s)) {
                return true;
            }
        }
        for (const Node *arm = child(inner, R_ARMS); arm; arm = arm->next) {
            if (names_parameter(c, child(arm, R_GUARD))) {
                return true;
            }
        }
    }
    for (const Node *n = inner; n && n->kind == N_IF; n = child(n, R_OTHERWISE)) {
        if (names_parameter(c, required(n, R_CONDITION))) {
            return true;
        }
    }
    return false;
}
bool reflects(Checker *c, const Node *node) {
    if (node->kind == N_FIELD && parameter(c, required(node, R_BASE))) {
        const Text name = spelling(c->syntax, token_of(node, R_NAME));
        if ((equals(name, "attr") || equals(name, "has")) &&
            !bound_method(c, reflected_type(c, required(node, R_BASE)), token_of(node, R_NAME))) {
            return true;
        }
        if (equals(name, "fields") || equals(name, "variants") || equals(name, "name") ||
            equals(name, "is_number") || equals(name, "is_enum") || equals(name, "is_copy")) {
            return true;
        }
    }
    if ((node->kind == N_COMPTIME_LET && names_parameter(c, node)) ||
        (node->kind == N_COMPTIME && chooses_instance(c, required(node, R_INNER)))) {
        return true;
    }
    for (size_t i = 0; i < node->count; ++i) {
        const Field *arg = &node->fields[i];
        if (arg->kind != CHILD && arg->kind != LIST) {
            continue;
        }
        for (const Node *child_node = arg->value.node; child_node; child_node = child_node->next) {
            if (reflects(c, child_node)) {
                return true;
            }
        }
    }
    return false;
}
const Turn *turn_named(Checker *c, const Node *n) {
    for (const Turn *turn = c->turn; turn; turn = turn->outer) {
        if (ident(c, n, turn->name)) {
            return turn;
        }
    }
    return NULL;
}
static bool property(Checker *c, const Node *n, const char *name) {
    return n->kind == N_FIELD && equals(spelling(c->syntax, token_of(n, R_NAME)), name);
}
Type reflected_type(Checker *c, const Node *n) {
    if (property(c, n, "type")) {
        const Turn *turn = turn_named(c, required(n, R_BASE));
        if (turn && turn->value.field) {
            return turn->value.field->type;
        }
    }
    if (n->kind != N_NAME) {
        return unknown;
    }
    const Turn *turn = turn_named(c, n);
    if (turn && !turn->value.variant && !turn->value.field) {
        return turn->value.owner;
    }
    if (ident(c, n, "Self") && c->function && c->function->owner.name) {
        return c->function->owner;
    }
    for (size_t i = 0; i < c->generics.count; i++) {
        const Parameter *p = c->generics.params[i];
        if (p->node->kind == N_TYPE_PARAM && ident(c, n, p->name)) {
            return c->generics.args[i].type;
        }
    }
    return unknown;
}

typedef struct {
    Type owner;
    const Variant *variant;
    size_t count;
    enum { NO_LIST, FIELD_LIST, VARIANT_LIST, INVALID_LIST } kind;
} List;
static List reflected_list(Checker *c, const Node *n) {
    const bool fields = property(c, n, "fields");
    if (!fields && !property(c, n, "variants")) {
        return (List){0};
    }
    const Node *base = required(n, R_BASE);
    const Turn *v = turn_named(c, base);
    if (v && v->value.variant && fields) {
        return (List){.owner = v->value.owner,
                      .variant = v->value.variant,
                      .count = v->value.variant->count,
                      .kind = FIELD_LIST};
    }
    Type type = reflected_type(c, base);
    if (type.kind == UNKNOWN) {
        return (List){0};
    }
    if (fields && type.kind == ENUM_TYPE) {
        diagnose(c->syntax,
                 (Problem){.span = token_of(n, R_NAME)->span,
                           .text = combine(
                               c->arena, "`", type.name,
                               "` is an enum: which fields a value of it has, its variant says")});
        return (List){.kind = INVALID_LIST};
    }
    List list = {.owner = type};
    if (fields) {
        list.kind = FIELD_LIST;
        list.count = type.record ? type.record->count : 0;
    } else {
        list.kind = VARIANT_LIST;
        list.count = type.kind == ENUM_TYPE ? type.record->variant_count : 0;
    }
    return list;
}
Turns turns(Checker *c, const Node *loop) {
    const Node *iterable = required(loop, R_ITERABLE);
    const Node *pat = required(loop, R_PATTERN);
    const List list = reflected_list(c, iterable);
    if (list.kind == NO_LIST) {
        check_error(c, iterable,
                    "a `comptime for` goes through the `fields` or the `variants` of a type");
        return (Turns){0};
    }
    if (list.kind == INVALID_LIST) {
        return (Turns){0};
    }
    if (pat->kind != N_NAME) {
        check_error(c, pat, "expected a name");
        return (Turns){0};
    }
    const char *name = copy_text(c->arena, spelling(c->syntax, pat->first));
    check_name(c->syntax, pat->first, name);
    if (list.count > 10000 - c->turn_count) {
        check_error(c, iterable,
                    "the `comptime for` loops of this body take more than 10000 turns");
        return (Turns){0};
    }
    c->turn_count += list.count;
    Turn *first = NEW(c->arena, Turn, list.count);
    for (size_t i = 0; i < list.count; ++i) {
        Turn *turn = &first[i];
        *turn = (Turn){.name = name, .outer = c->turn, .value = {.owner = list.owner}};
        if (list.kind == FIELD_LIST) {
            const size_t offset = list.variant ? list.variant->start : 0;
            turn->value.field = &list.owner.record->members[offset + i];
        } else {
            turn->value.variant = &list.owner.record->variants[i];
        }
    }
    return (Turns){first, list.count};
}
Expr *turns_block(Checker *c, const Node *n, const Node *loop) {
    const Turn *outer = c->turn;
    Loop *saved = c->loop;
    c->loop = NULL;
    const Turns list = turns(c, loop);
    Expr *block = make_expr(c, n, BLOCK, unit, NULL);
    Expr **tail = &block->first;
    for (size_t i = 0; i < list.count; ++i) {
        c->turn = &list.first[i];
        *tail = check_as(c, required(loop, R_BODY), unit, DISCARD);
        tail = &(*tail)->next;
    }
    c->turn = outer;
    c->loop = saved;
    return block;
}
const char *reflected_name(Checker *c, const Node *n) {
    if (!property(c, n, "name")) {
        return NULL;
    }
    const Node *base = required(n, R_BASE);
    const Turn *turn = turn_named(c, base);
    if (turn) {
        if (turn->value.field) {
            return turn->value.field->name;
        }
        if (turn->value.variant) {
            return turn->value.variant->name;
        }
    }
    Type type = reflected_type(c, base);
    return type.kind == UNKNOWN ? NULL : type.name;
}
static Expr *counted(Checker *c, const Node *n, size_t count) {
    Expr *e = make_expr(c, n, LITERAL, primitive("usize"), NULL);
    e->value.bits = count;
    return e;
}
Expr *reflected_value(Checker *c, const Node *n) {
    const char *name = reflected_name(c, n);
    if (name) {
        Expr *e =
            make_expr(c, n, LITERAL, reference_to(c->arena, SHARED_REF, primitive("Str")), NULL);
        e->value.text = (Text){name, strlen(name)};
        return e;
    }
    const Node *base = required(n, R_BASE);
    const Turn *turn = turn_named(c, base);
    if (turn && turn->value.variant && property(c, n, "index")) {
        return counted(c, n, turn->value.variant->index);
    }
    Type type = reflected_type(c, base);
    if (type.kind == UNKNOWN) {
        return NULL;
    }
    bool answer = false;
    if (property(c, n, "is_number")) {
        answer = type.kind == SIGNED || type.kind == UNSIGNED || type.kind == FLOAT;
    } else if (property(c, n, "is_copy")) {
        answer = copyable(type);
    } else if (property(c, n, "is_enum")) {
        answer = type.kind == ENUM_TYPE;
    } else {
        return NULL;
    }
    Expr *e = make_expr(c, n, LITERAL, primitive("bool"), NULL);
    e->value.bits = answer;
    return e;
}

static const char *field_argument(Checker *c, const Node *arg) {
    const char *reflected = reflected_name(c, arg);
    if (reflected) {
        return reflected;
    }
    const Type text = reference_to(c->arena, SHARED_REF, primitive("Str"));
    const Expr *value = check_as(c, arg, text, GIVEN);
    if (!same_type(text, value->type)) {
        return NULL;
    }
    if (value->kind != LITERAL) {
        check_error(c, arg,
                    "`field` takes a name known as the program is compiled, as a field's `name`");
        return NULL;
    }
    return copy_text(c->arena, value->value.text);
}

static const char *variant_name(Arena *arena, Type owner, const Variant *variant) {
    return combine(arena, owner.name, ".", variant->name);
}

static Expr *payload_field(Checker *c, const Node *n, const Expr *payload, const Turn *turn,
                           const char *name) {
    const Variant *variant = payload->value.variant;
    if (turn &&
        (!same_type(turn->value.owner, payload->type) || turn->value.field->variant != variant)) {
        const char *source = turn->value.field->variant ? variant_name(c->arena, turn->value.owner,
                                                                       turn->value.field->variant)
                                                        : turn->value.owner.name;
        const char *start =
            combine(c->arena, "this reads a field of `", source, "`, and the value is of `");
        check_error(c, n,
                    combine(c->arena, start, variant_name(c->arena, payload->type, variant),
                            "`: `field` reads one by its name"));
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    for (const Expr *part = payload->first; part; part = part->next) {
        if (!strcmp(part->label->name, name)) {
            Binding *binding = part->value.binding;
            Expr *e = make_expr(c, n, BINDING, binding->type, NULL);
            e->value.binding = binding;
            return same_type(binding->type, part->label->type) ? e : deref(c, n, e);
        }
    }
    const char *start =
        combine(c->arena, "`", variant_name(c->arena, payload->type, variant), "` has no field `");
    check_error(c, required(n, R_ARGS), combine(c->arena, start, name, "`"));
    return make_expr(c, n, LITERAL, unknown, NULL);
}

static Expr *projection(Checker *c, const Node *n, Expr *value, const Member *field) {
    if (field->declaration) {
        const size_t before = c->syntax->error_count;
        check_field_visibility(c, value->type, field, span_of(n), IMPLICIT_FIELD);
        if (c->syntax->error_count != before) {
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
    }
    Expr *e = make_expr(c, n, PROJECT, field->type, value);
    e->value.member = field;
    return e;
}

Expr *field_by_name(Checker *c, const Node *n, Expr *value) {
    const Node *arg = required(n, R_ARGS);
    const char *name = field_argument(c, arg);
    if (!name) {
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    value = auto_deref(c, value);
    const Member *field = member_of(value->type, name);
    if (!field) {
        const char *start = combine(c->arena, "`", value->type.name, "` has no field `");
        check_error(c, arg, combine(c->arena, start, name, "`"));
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    return projection(c, n, value, field);
}

Expr *reflected_call(Checker *c, const Node *n, const Node *callee) {
    const Node *base = required(callee, R_BASE);
    const Node *arg = child(n, R_ARGS);
    if (property(c, callee, "len")) {
        const List list = reflected_list(c, base);
        if (list.kind == NO_LIST) {
            return NULL;
        }
        if (list.kind == INVALID_LIST || !arguments(c, n, 0)) {
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
        return counted(c, n, list.count);
    }
    if (!arg || arg->next) {
        return NULL;
    }
    if (property(c, callee, "attr") || property(c, callee, "has")) {
        return marker_call(c, n, callee, arg);
    }
    const Turn *turn = property(c, callee, "get") ? turn_named(c, arg) : NULL;
    const Member *field = turn ? turn->value.field : NULL;
    if (!field && !property(c, callee, "field")) {
        return NULL;
    }
    if (base->kind == N_NAME) {
        const Binding *binding =
            local_binding(c, copy_text(c->arena, spelling(c->syntax, base->first)));
        if (binding && binding->payload &&
            !(c->function->constant && binding->function != c->function)) {
            const char *name = field ? field->name : field_argument(c, arg);
            return name ? payload_field(c, n, binding->payload, turn, name)
                        : make_expr(c, n, LITERAL, unknown, NULL);
        }
    }
    if (!field) {
        return NULL;
    }
    Expr *value = auto_deref(c, check_as(c, base, unknown, PLACE));
    if (value->type.kind == UNKNOWN) {
        return value;
    }
    if (!same_type(value->type, turn->value.owner) || field->variant) {
        const char *source = field->variant
                                 ? variant_name(c->arena, turn->value.owner, field->variant)
                                 : turn->value.owner.name;
        const char *start =
            combine(c->arena, "this reads a field of `", source, "`, and the value is `");
        check_error(c, n,
                    combine(c->arena, start, value->type.name, "`: `field` reads one by its name"));
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    return projection(c, n, value, field);
}
