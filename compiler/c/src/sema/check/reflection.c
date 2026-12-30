#include "reflection.h"
#include "comptime.h"
#include "loop_frame.h"
#include "sema/resolve/traits.h"
#include "sema/types/instance.h"
#include <assert.h>
#include <string.h>

// The most turns that the `comptime for` loops of a body take together.
enum { TURNS_MAX = 10000 };

static bool ident(const Checker *c, const Node *n, const char *name) {
    return n->kind == N_NAME && equals(spelling(c->syntax, n->first), name);
}
static bool parameter_word(const Checker *c, Text word) {
    if (c->function->owner.name && equals(word, "Self")) {
        return true;
    }
    for (size_t i = 0; i < c->generics.count; ++i) {
        if (equals(word, c->generics.params[i]->name)) {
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
        if (parameter_word(c, spelling(c->syntax, t))) {
            return true;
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
bool type_property(Text name) {
    return equals(name, "fields") || equals(name, "variants") || equals(name, "name") ||
           equals(name, "is_number") || equals(name, "is_enum") || equals(name, "is_copy") ||
           equals(name, "id");
}
static bool bound_function(Checker *c, Text method) {
    const char *name = copy_text(c->arena, method);
    for (size_t i = 0; i < c->generics.count; ++i) {
        for (const Bound *b = c->generics.params[i]->bounds; b; b = b->next) {
            if (trait_item(b->trait, name)) {
                return true;
            }
        }
    }
    return false;
}
static bool parameter_field(const Checker *c, const Node *node) {
    const Node *base = required(node, R_BASE);
    while (base->kind == N_PAREN) {
        base = required(base, R_INNER);
    }
    return base->kind == N_NAME && parameter_word(c, spelling(c->syntax, base->first));
}
bool reflects(Checker *c, const Node *node) {
    if (node->kind == N_FIELD && parameter_field(c, node) &&
        type_property(spelling(c->syntax, token_of(node, R_NAME)))) {
        return true;
    }
    if (((node->kind == N_COMPTIME_LET || node->kind == N_COMPTIME_CHECK) &&
         names_parameter(c, node)) ||
        (node->kind == N_COMPTIME && chooses_instance(c, required(node, R_INNER)))) {
        return true;
    }
    for (size_t i = 0; i < node->count; ++i) {
        const Field *arg = &node->fields[i];
        if (arg->kind != CHILD && arg->kind != LIST) {
            continue;
        }
        for (const Node *child_node = arg->value.node; child_node; child_node = child_node->next) {
            const Node *part = child_node;
            if (node->kind == N_CALL && arg->role == R_CALLEE) {
                // `T.name()` calls a method. Only the two marker queries can reflect here.
                const Node *called = part->kind == N_GENERIC ? required(part, R_BASE) : part;
                if (called->kind == N_FIELD) {
                    const Text name = spelling(c->syntax, token_of(called, R_NAME));
                    if ((equals(name, "attr") || equals(name, "has")) &&
                        parameter_field(c, called) && !bound_function(c, name)) {
                        return true;
                    }
                    const Node *types = called == part ? NULL : child(part, R_ARGS);
                    for (const Node *type = types; type; type = type->next) {
                        if (reflects(c, type)) {
                            return true;
                        }
                    }
                    part = required(called, R_BASE);
                }
            }
            if (reflects(c, part)) {
                return true;
            }
        }
    }
    return false;
}
bool in_turn(const Checker *c) {
    const Turn *turn = c->turn;
    while (turn && !turn->loop) {
        turn = turn->outer;
    }
    return turn != NULL;
}
const Turn *turn_of_name(const Checker *c, const char *name) {
    for (const Turn *turn = c->turn; turn; turn = turn->outer) {
        if (!strcmp(turn->name, name)) {
            for (const Binding *b = c->bindings; b && b != turn->bindings; b = b->outer) {
                if (!strcmp(b->name, name)) {
                    return NULL;
                }
            }
            return turn;
        }
    }
    return NULL;
}
const Turn *turn_named(const Checker *c, const Node *n) {
    return c->turn && n->kind == N_NAME ? turn_of_name(c, token_text(c->syntax, n->first)) : NULL;
}
const Turn *variant_call(Checker *c, const Node *call) {
    const Turn *turn = call->kind == N_CALL ? turn_named(c, required(call, R_CALLEE)) : NULL;
    return turn && turn->value.kind == REFLECT_VARIANT ? turn : NULL;
}
static bool property(Checker *c, const Node *n, const char *name) {
    return n->kind == N_FIELD && equals(spelling(c->syntax, token_of(n, R_NAME)), name);
}
static Reflected reflected_base(Checker *c, const Node *n) {
    const Turn *turn = turn_named(c, n);
    if (turn) {
        return turn->value;
    }
    if (ident(c, n, "Self") && c->function && c->function->owner.name) {
        return (Reflected){.kind = REFLECT_TYPE, .owner = c->function->owner};
    }
    for (size_t i = 0; i < c->generics.count; i++) {
        const Parameter *p = c->generics.params[i];
        if (p->node->kind == N_TYPE_PARAM && ident(c, n, p->name) && !local_binding(c, p->name)) {
            return (Reflected){.kind = REFLECT_TYPE, .owner = c->generics.args[i].type};
        }
    }
    return (Reflected){0};
}
static Reflected no_property(Checker *c, const Node *n, const char *subject, const char *why) {
    const Token *at = token_of(n, R_NAME);
    const char *name = token_text(c->syntax, at);
    const char *prefix = combine(c->arena, subject, " has no `", name);
    diagnose(c->syntax, (Problem){.span = at->span, .text = combine(c->arena, prefix, "`: ", why)});
    return (Reflected){.kind = INVALID_REFLECTION};
}
static size_t type_id(Checker *c, Type type) {
    IdentifiedType **at = &c->checked->identified;
    size_t id = 0;
    while (*at && !same_type((*at)->type, type)) {
        at = &(*at)->next;
        ++id;
    }
    if (!*at) {
        *at = NEW(c->arena, IdentifiedType, 1);
        **at = (IdentifiedType){.type = type};
    }
    return id;
}
static Expr *field_default(Checker *c, const Node *n, Reflected of) {
    Function *f = of.part.field->fallback->function;
    if (!f) {
        collect_defaults(c->checked, named_record(of.owner)->item->value.record);
        f = of.part.field->fallback->function;
    }
    assert(f);
    const Generics g = fresh_arguments(c->arena, f->generics);
    infer(g, f->owner, of.owner);
    return constant_instance(c, n, f, g);
}
Reflected read_reflected(Checker *c, const Node *n) {
    while (n->kind == N_PAREN) {
        n = required(n, R_INNER);
    }
    if (n->kind == N_NAME) {
        return reflected_base(c, n);
    }
    if (n->kind != N_FIELD) {
        return (Reflected){0};
    }
    const Node *base = required(n, R_BASE);
    const Reflected of = read_reflected(c, base);
    const Type type = of.owner;
    switch (of.kind) {
    case NOT_REFLECTED:
    case INVALID_REFLECTION:
        return of;
    case REFLECT_TYPE:
        if (type.kind == UNKNOWN) {
            // The type is wrong, which is told of, and nothing is known of it.
            return (Reflected){.kind = INVALID_REFLECTION};
        }
        if (property(c, n, "name")) {
            return (Reflected){.kind = REFLECT_TEXT, .part.text = type.name};
        }
        if ((property(c, n, "fields") || property(c, n, "variants")) && record_if_any(type) &&
            whole_record(type)->invalid_fields) {
            // Which it has is not known, as one of them is wrong, which is told of.
            return (Reflected){.kind = INVALID_REFLECTION};
        }
        if (property(c, n, "fields")) {
            if (type.kind == ENUM_TYPE) {
                diagnose(
                    c->syntax,
                    (Problem){
                        .span = token_of(n, R_NAME)->span,
                        .text = combine(
                            c->arena, "`", type.name,
                            "` is an enum: which fields a value of it has, its variant says")});
                return (Reflected){.kind = INVALID_REFLECTION};
            }
            return (Reflected){.kind = REFLECT_FIELDS, .owner = type};
        }
        if (property(c, n, "variants")) {
            return (Reflected){.kind = REFLECT_VARIANTS, .owner = type};
        }
        if (property(c, n, "is_number")) {
            return (Reflected){.kind = REFLECT_BOOL,
                               .part.number = type.kind == SIGNED || type.kind == UNSIGNED ||
                                              type.kind == FLOAT};
        }
        if (property(c, n, "is_copy")) {
            return (Reflected){.kind = REFLECT_BOOL, .part.number = copyable(type)};
        }
        if (property(c, n, "is_enum")) {
            return (Reflected){.kind = REFLECT_BOOL, .part.number = type.kind == ENUM_TYPE};
        }
        if (property(c, n, "id")) {
            return (Reflected){.kind = REFLECT_ID, .part.number = type_id(c, type)};
        }
        if (ident(c, base, "Self") && c->function && !c->function->trait) {
            return (Reflected){0};
        }
        return no_property(
            c, n, "a type",
            "`name`, `fields`, `variants`, `is_copy`, `is_enum`, `is_number` and `id` are read "
            "of one");
    case REFLECT_FIELD:
        if (property(c, n, "name")) {
            return (Reflected){.kind = REFLECT_TEXT, .part.text = of.part.field->name};
        }
        if (property(c, n, "type")) {
            return (Reflected){.kind = REFLECT_TYPE, .owner = of.part.field->type};
        }
        if (property(c, n, "has_default")) {
            return (Reflected){.kind = REFLECT_BOOL,
                               .part.number = of.part.field->fallback != NULL};
        }
        if (property(c, n, "default")) {
            if (of.part.field->fallback) {
                return (Reflected){.kind = REFLECT_DEFAULT, .owner = type, .part = of.part};
            }
            const char *start = combine(c->arena, "the field `", of.part.field->name,
                                        "` has no default: `has_default` asks whether there is");
            diagnose(c->syntax, (Problem){.span = token_of(n, R_NAME)->span, .text = start});
            return (Reflected){.kind = INVALID_REFLECTION};
        }
        return no_property(c, n, "a field of a type",
                           "`name`, `type`, `has_default` and `default` are read of one");
    case REFLECT_VARIANT:
        if (property(c, n, "name")) {
            return (Reflected){.kind = REFLECT_TEXT, .part.text = of.part.variant->name};
        }
        if (property(c, n, "index")) {
            return (Reflected){.kind = REFLECT_INDEX, .part.number = of.part.variant->index};
        }
        if (property(c, n, "fields")) {
            return (Reflected){
                .kind = REFLECT_FIELDS, .owner = type, .part.variant = of.part.variant};
        }
        return no_property(c, n, "a variant of a type",
                           "`name`, `index` and `fields` are read of one");
    case REFLECT_FIELDS:
    case REFLECT_VARIANTS:
        return no_property(c, n, "a list of fields or of variants",
                           "`len()` counts one, and a `comptime for` goes through it");
    case REFLECT_TEXT:
    case REFLECT_BOOL:
    case REFLECT_INDEX:
    case REFLECT_ID:
    case REFLECT_DEFAULT:
        return no_property(c, n, "what is read of a type",
                           "it is a text, a `bool`, a number or the default of a field");
    }
    return (Reflected){0};
}
Type reflected_type(Checker *c, const Node *n) {
    const Reflected value = read_reflected(c, n);
    return value.kind == REFLECT_TYPE ? value.owner : unknown_type();
}
static size_t list_count(Reflected list) {
    const Record *record = whole_record(list.owner);
    if (!record) {
        return 0;
    }
    if (list.kind == REFLECT_VARIANTS) {
        return record->variant_count;
    }
    return list.part.variant ? list.part.variant->count : record->count;
}
Turns turns(Checker *c, const Node *loop) {
    const Node *iterable = required(loop, R_ITERABLE);
    const Node *pat = required(loop, R_PATTERN);
    const Reflected list = read_reflected(c, iterable);
    if (list.kind == INVALID_REFLECTION) {
        return (Turns){0};
    }
    if (list.kind != REFLECT_FIELDS && list.kind != REFLECT_VARIANTS) {
        check_error(c, iterable,
                    "a `comptime for` goes through the `fields` or the `variants` of a type");
        return (Turns){0};
    }
    if (pat->kind != N_NAME) {
        check_error(c, pat, "expected a name");
        return (Turns){0};
    }
    const char *name = token_text(c->syntax, pat->first);
    check_name(c->syntax, pat->first, name);
    if (list.owner.kind == TYPE_PARAM && c->layout && c->layout->derived) {
        Turn *turn = NEW(c->arena, Turn, 1);
        *turn = (Turn){.name = name,
                       .loop = loop,
                       .outer = c->turn,
                       .bindings = c->bindings,
                       .value = {.owner = list.owner}};
        if (list.kind == REFLECT_FIELDS) {
            Member *field = NEW(c->arena, Member, 1);
            *field = (Member){.name = list.owner.name, .type = list.owner};
            // The declaration sees the parameter. Its regions follow the field of each turn.
            ReflectedParameter *source = NEW(c->arena, ReflectedParameter, 1);
            *source = (ReflectedParameter){.owner = parameter_if_any(list.owner), .loop = loop};
            Parameter *p = NEW(c->arena, Parameter, 1);
            *p = *type_parameter(list.owner);
            p->reflected = source;
            field->type.data.parameter = p;
            turn->value.kind = REFLECT_FIELD;
            turn->value.part.field = field;
        } else {
            Variant *variant = NEW(c->arena, Variant, 1);
            *variant = (Variant){.name = list.owner.name};
            turn->value.kind = REFLECT_VARIANT;
            turn->value.part.variant = variant;
        }
        return (Turns){.first = turn, .count = 1, .is_known = true};
    }
    const size_t count = list_count(list);
    if (count > TURNS_MAX - c->body->turn_count) {
        check_error(c, iterable,
                    combine(c->arena, "the `comptime for` loops of one body take more than ",
                            numeral(c->arena, TURNS_MAX), " turns"));
        return (Turns){0};
    }
    c->body->turn_count += count;
    Turn *first = NEW(c->arena, Turn, count);
    for (size_t i = 0; i < count; ++i) {
        Turn *turn = &first[i];
        *turn = (Turn){.name = name,
                       .loop = loop,
                       .outer = c->turn,
                       .bindings = c->bindings,
                       .value = {.owner = list.owner}};
        if (list.kind == REFLECT_FIELDS) {
            const size_t offset = list.part.variant ? list.part.variant->start : 0;
            turn->value.kind = REFLECT_FIELD;
            turn->value.part.field = &record_of(list.owner)->members[offset + i];
        } else {
            turn->value.kind = REFLECT_VARIANT;
            turn->value.part.variant = &record_of(list.owner)->variants[i];
        }
    }
    return (Turns){.first = first, .count = count, .is_known = true};
}
Expr *turns_block(Checker *c, const Node *n, const Node *loop) {
    const Turn *outer = c->turn;
    LoopFrame frame = {.kind = UNROLLED, .outer = c->frame};
    c->frame = &frame;
    const Turns list = turns(c, loop);
    Expr *block =
        list.is_known ? statements(c, n, NULL) : make_expr(c, n, LITERAL, unknown_type(), NULL);
    Expr **tail = &block->first;
    for (size_t i = 0; i < list.count; ++i) {
        c->turn = &list.first[i];
        *tail = check_as(c, required(loop, R_BODY), unit_type(), DISCARD);
        tail = &(*tail)->next;
    }
    c->turn = outer;
    c->frame = frame.outer;
    return block;
}
const char *reflected_name(Checker *c, const Node *n) {
    const Reflected value = read_reflected(c, n);
    return value.kind == REFLECT_TEXT ? value.part.text : NULL;
}
static Expr *counted(Checker *c, const Node *n, size_t count) {
    Expr *e = make_expr(c, n, LITERAL, primitive("usize"), NULL);
    e->value.bits = count;
    return e;
}
Expr *reflected_value(Checker *c, const Node *n) {
    const Reflected value = read_reflected(c, n);
    switch (value.kind) {
    case NOT_REFLECTED:
        return NULL;
    case REFLECT_TEXT: {
        Expr *e =
            make_expr(c, n, LITERAL, reference_to(c->arena, SHARED_REF, primitive("Str")), NULL);
        e->value.text = (Text){.data = value.part.text, .length = strlen(value.part.text)};
        return e;
    }
    case REFLECT_BOOL: {
        Expr *e = make_expr(c, n, LITERAL, primitive("bool"), NULL);
        e->value.bits = value.part.number;
        return e;
    }
    case REFLECT_INDEX:
        return counted(c, n, value.part.number);
    case REFLECT_ID: {
        Expr *e = make_expr(c, n, LITERAL, primitive("u64"), NULL);
        e->value.bits = value.part.number;
        return e;
    }
    case REFLECT_DEFAULT:
        return field_default(c, n, value);
    case INVALID_REFLECTION:
        break;
    default:
        check_error(c, n, "expected a value");
        break;
    }
    return make_expr(c, n, LITERAL, unknown_type(), NULL);
}

static const char *field_argument(Checker *c, const Node *arg) {
    const char *name = reflected_name(c, arg);
    if (name) {
        return name;
    }
    const Type text = reference_to(c->arena, SHARED_REF, primitive("Str"));
    const Expr *value = check_as(c, arg, text, GIVEN);
    if (!same_type(text, value->type)) {
        return NULL;
    }
    if (value->kind != LITERAL) {
        check_error(c, arg,
                    "`field` takes a name in `< >` that is known as the program is compiled, as a "
                    "field's `name`");
        return NULL;
    }
    return copy_text(c->arena, value->value.text);
}

// The one argument of `n`, a call of a function that the compiler answers, in `< >`, as `X` in
// `x.has<X>()`, or in its parentheses, which `known_right` reports.
static const Node *asked_for(const Node *n) {
    const Node *callee = required(n, R_CALLEE);
    const Node *types = callee->kind == N_GENERIC ? child(callee, R_ARGS) : NULL;
    const Node *args = child(n, R_ARGS);
    if (types && args) {
        return NULL;
    }
    const Node *one = types ? types : args;
    return one && !one->next ? one : NULL;
}
bool known_right(Checker *c, const Node *n, const Node *callee) {
    const Node *arg = child(n, R_ARGS);
    if (!arg) {
        return true;
    }
    const char *start =
        combine(c->arena, "what is known as the program is compiled stands in `< >`: `",
                token_text(c->syntax, token_of(callee, R_NAME)), "<");
    check_error(
        c, n,
        combine(c->arena, start, copy_text(c->arena, span_text(c->syntax, span_of(arg))), ">()`"));
    return false;
}

static const char *variant_name(Arena *arena, Type owner, const Variant *variant) {
    return combine(arena, owner.name, ".", variant->name);
}

static Expr *payload_field(Checker *c, const Node *n, const Expr *payload, const Turn *turn,
                           const char *name) {
    const Variant *variant = payload->value.variant;
    if (turn && (!same_type(turn->value.owner, payload->type) ||
                 turn->value.part.field->variant != variant)) {
        const char *source =
            turn->value.part.field->variant
                ? variant_name(c->arena, turn->value.owner, turn->value.part.field->variant)
                : turn->value.owner.name;
        const char *start =
            combine(c->arena, "this reads a field of `", source, "`, and the value is of `");
        check_error(c, n,
                    combine(c->arena, start, variant_name(c->arena, payload->type, variant),
                            "`: `field` reads one by its name"));
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    for (const Expr *part = payload->first; part; part = part->next) {
        if (!strcmp(part->label->name, name)) {
            Binding *binding = part->value.binding;
            Expr *e = make_expr(c, n, BINDING, binding->type, NULL);
            e->value.binding = binding;
            return binds_loan(part) ? deref(c, n, e) : e;
        }
    }
    const char *start =
        combine(c->arena, "`", variant_name(c->arena, payload->type, variant), "` has no field `");
    check_error(c, asked_for(n), combine(c->arena, start, name, "`"));
    return make_expr(c, n, LITERAL, unknown_type(), NULL);
}

static Expr *projection(Checker *c, const Node *n, Expr *value, const Member *field, Span at) {
    if (field->declaration && !check_field_visibility(c, value->type, field, at, IMPLICIT_FIELD)) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Expr *e = make_expr(c, n, PROJECT, field->type, value);
    e->value.member = field;
    return e;
}

Expr *field_by_name(Checker *c, const Node *n, const Node *callee, Expr *value) {
    const Node *arg = asked_for(n);
    if (!arg) {
        return NULL;
    }
    const char *name = known_right(c, n, callee) ? field_argument(c, arg) : NULL;
    if (!name) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    value = auto_deref(c, value);
    const Member *field = member_of(value->type, name);
    if (!field) {
        const char *start = combine(c->arena, "`", value->type.name, "` has no field `");
        check_error(c, arg, combine(c->arena, start, name, "`"));
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    return projection(c, n, value, field, span_of(arg));
}

Expr *reflected_call(Checker *c, const Node *n, const Node *callee) {
    const Node *base = required(callee, R_BASE);
    const bool plain = required(n, R_CALLEE)->kind != N_GENERIC;
    if (plain && !child(n, R_ARGS) && property(c, callee, "len")) {
        const Reflected list = read_reflected(c, base);
        if (list.kind == REFLECT_FIELDS || list.kind == REFLECT_VARIANTS) {
            return counted(c, n, list_count(list));
        }
        if (list.kind == INVALID_REFLECTION) {
            return make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
        return NULL;
    }
    const Node *arg = asked_for(n);
    if (!arg) {
        return NULL;
    }
    if (property(c, callee, "attr") || property(c, callee, "has")) {
        return marker_call(c, n, callee, arg);
    }
    const Turn *turn = property(c, callee, "get") ? turn_named(c, arg) : NULL;
    const Member *field = turn && turn->value.kind == REFLECT_FIELD ? turn->value.part.field : NULL;
    if (!field && !property(c, callee, "field")) {
        return NULL;
    }
    if (base->kind == N_NAME) {
        const Binding *binding = local_binding(c, token_text(c->syntax, base->first));
        if (binding && binding->payload &&
            !(c->function->constant && binding->function != c->function)) {
            const char *name = !known_right(c, n, callee) ? NULL
                               : field                    ? field->name
                                                          : field_argument(c, arg);
            return name ? payload_field(c, n, binding->payload, turn, name)
                        : make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
    }
    if (!field || starts_type(c, base)) {
        return NULL;
    }
    if (!known_right(c, n, callee)) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Expr *value = auto_deref(c, check_as(c, base, unknown_type(), PLACE));
    if (value->type.kind == UNKNOWN) {
        return value;
    }
    if (!same_type(value->type, turn->value.owner) || field->variant) {
        const char *source = field->variant
                                 ? variant_name(c->arena, turn->value.owner, field->variant)
                                 : turn->value.owner.name;
        const char *start =
            combine(c->arena, "this reads a field of `", source, "`, and the value is ");
        check_error(c, n,
                    combine(c->arena, start, type_phrase(c->arena, value->type),
                            ": `field` reads one by its name"));
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    return projection(c, n, value, field, span_of(n));
}
