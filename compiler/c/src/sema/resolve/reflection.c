#include "reflection.h"
#include "base/arena.h"
#include "checker.h"
#include "names.h"
#include "path.h"
#include "refusals.h"
#include "scope.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/made_for.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type_name.h"
#include "type_read.h"
#include <assert.h>
#include <string.h>

static bool ident(const Checker *c, const Node *n, const char *name) {
    return n->kind == N_NAME && equals(spelling(c->syntax, n->first), name);
}

bool type_property(Text name) {
    return equals(name, "fields") || equals(name, "variants") || equals(name, "name") ||
           equals(name, "is_number") || equals(name, "is_enum") || equals(name, "is_copy") ||
           equals(name, "id");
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

bool asks(Checker *c, const Node *n, const char *name) {
    const Token *at = n->kind == N_FIELD ? token_of(n, R_NAME) : NULL;
    return at && at->kind != T_MADE && equals(spelling(c->syntax, at), name);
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

typedef struct {
    const char *subject, *has;
} Reading;

// How a message names `of`, and what is read of one.
static Reading reading(Reflected of) {
    switch (of.kind) {
    case REFLECT_TYPE:
        return (Reading){
            "a type",
            "`name`, `fields`, `variants`, `is_copy`, `is_enum`, `is_number` and `id` are read "
            "of one"};
    case REFLECT_FIELD:
        return (Reading){"a field of a type", "`name`, `type` and `default` are read of one"};
    case REFLECT_VARIANT:
        return (Reading){"a variant of a type", "`name`, `index` and `fields` are read of one"};
    case REFLECT_FIELDS:
    case REFLECT_VARIANTS:
        return (Reading){"a list of fields or of variants",
                         "`len()` counts one, and a `comptime for` goes through it"};
    default:
        return (Reading){"what is read of a type",
                         "it is a text, a `bool`, a number or the default of a field"};
    }
}

void no_reflected_value(Checker *c, const Node *n, Reflected of) {
    if (of.kind == REFLECT_FIELD || of.kind == REFLECT_VARIANT || of.kind == REFLECT_FIELDS ||
        of.kind == REFLECT_VARIANTS) {
        const Reading is = reading(of);
        check_error(c, n, COMBINE(c->arena, is.subject, " is no value: ", is.has));
    } else {
        not_a_value(c, n);
    }
}

static Reflected no_property(Checker *c, const Node *n, Reflected of) {
    const Reading is = reading(of);
    const Token *at = token_of(n, R_NAME);
    const char *name = token_text(c->syntax, at);
    diagnose(c->syntax,
             (Problem){.span = at->span,
                       .text = COMBINE(c->arena, is.subject, " has no `", name, "`: ", is.has)});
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

static Reflected read_of(Checker *c, const Node *n, Reflected of);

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
    return read_of(c, n, read_reflected(c, required(n, R_BASE)));
}

// What `n`, a name after a dot, reads `of` what stands before it.
static Reflected read_of(Checker *c, const Node *n, Reflected of) {
    const Node *base = required(n, R_BASE);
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
        if (asks(c, n, "name")) {
            return (Reflected){.kind = REFLECT_TEXT, .part.text = type.name};
        }
        if ((asks(c, n, "fields") || asks(c, n, "variants")) && record_if_any(type) &&
            whole_record(type)->invalid_fields) {
            // Which it has is not known, as one of them is wrong, which is told of.
            return (Reflected){.kind = INVALID_REFLECTION};
        }
        if (asks(c, n, "fields")) {
            if (type.kind == ENUM_TYPE) {
                diagnose(
                    c->syntax,
                    (Problem){
                        .span = token_of(n, R_NAME)->span,
                        .text = COMBINE(
                            c->arena, "`", type.name,
                            "` is an enum: which fields a value of it has, its variant says")});
                return (Reflected){.kind = INVALID_REFLECTION};
            }
            return (Reflected){.kind = REFLECT_FIELDS, .owner = type};
        }
        if (asks(c, n, "variants")) {
            return (Reflected){.kind = REFLECT_VARIANTS, .owner = type};
        }
        if (asks(c, n, "is_number")) {
            return (Reflected){.kind = REFLECT_BOOL,
                               .part.number = type.kind == SIGNED || type.kind == UNSIGNED ||
                                              type.kind == FLOAT};
        }
        if (asks(c, n, "is_copy")) {
            return (Reflected){.kind = REFLECT_BOOL, .part.number = copyable(type)};
        }
        if (asks(c, n, "is_enum")) {
            return (Reflected){.kind = REFLECT_BOOL, .part.number = type.kind == ENUM_TYPE};
        }
        if (asks(c, n, "id")) {
            return (Reflected){.kind = REFLECT_ID, .part.number = type_id(c, type)};
        }
        if (ident(c, base, "Self") && c->function && !c->function->trait) {
            return (Reflected){0};
        }
        return no_property(c, n, of);
    case REFLECT_FIELD:
        if (asks(c, n, "name")) {
            return (Reflected){.kind = REFLECT_TEXT, .part.text = of.part.field->name};
        }
        if (asks(c, n, "type") && c->reading_header) {
            diagnose(c->syntax,
                     (Problem){.span = token_of(n, R_NAME)->span,
                               .text = "a bound names no `type` of a field, as it is read before "
                                       "the fields of any type are"});
            return (Reflected){.kind = INVALID_REFLECTION};
        }
        if (asks(c, n, "type")) {
            return (Reflected){.kind = REFLECT_TYPE, .owner = of.part.field->type};
        }
        if (asks(c, n, "default")) {
            return (Reflected){.kind = REFLECT_DEFAULT, .owner = type, .part = of.part};
        }
        return no_property(c, n, of);
    case REFLECT_VARIANT:
        if (asks(c, n, "name")) {
            return (Reflected){.kind = REFLECT_TEXT,
                               .part.text = of.part.variant ? of.part.variant->name : type.name};
        }
        if (asks(c, n, "index")) {
            return (Reflected){.kind = REFLECT_INDEX,
                               .part.number = of.part.variant ? of.part.variant->index : 0};
        }
        if (asks(c, n, "fields")) {
            return (Reflected){
                .kind = REFLECT_FIELDS, .owner = type, .part.variant = of.part.variant};
        }
        return no_property(c, n, of);
    case REFLECT_FIELDS:
    case REFLECT_VARIANTS:
    case REFLECT_TEXT:
    case REFLECT_BOOL:
    case REFLECT_INDEX:
    case REFLECT_ID:
    case REFLECT_DEFAULT:
        return no_property(c, n, of);
    }
    return (Reflected){0};
}

size_t list_count(Reflected list) {
    const Record *record = whole_record(list.owner);
    if (list.kind == REFLECT_VARIANTS && list.owner.kind != ENUM_TYPE) {
        return list.owner.kind == UNIT || (record && !record->closure);
    }
    if (!record) {
        return 0;
    }
    if (list.kind == REFLECT_VARIANTS) {
        return record->variant_count;
    }
    return list.part.variant ? list.part.variant->count : record->count;
}

void too_many_turns(Checker *c, const Node *iterable) {
    check_error(c, iterable,
                COMBINE(c->arena, "the `comptime for` loops of one body take more than ",
                        numeral(c->arena, TURNS_MAX), " turns"));
}

// What a `comptime for` of a body goes through: also the `fields` or the `variants` of a type that
// is named, as `Vec4.fields`.
static Reflected looped_list(Checker *c, const Node *iterable) {
    const Reflected list = read_reflected(c, iterable);
    if (list.kind != NOT_REFLECTED || c->layout ||
        !(asks(c, iterable, "fields") || asks(c, iterable, "variants"))) {
        return list;
    }
    const Node *base = required(iterable, R_BASE);
    const Node *head = base->kind == N_GENERIC ? required(base, R_BASE) : base;
    const ItemPath path = read_path(c, head);
    const bool is_type = path.kind == PATH_ITEM
                             ? path.item->node->kind == N_STRUCT ||
                                   path.item->node->kind == N_ENUM || type_name(path.item)
                             : head->kind == N_NAME && path.kind != PATH_BODY &&
                                   primitive(token_text(c->syntax, head->first)).kind != UNKNOWN;
    if (!is_type) {
        return list;
    }
    return read_of(c, iterable,
                   (Reflected){.kind = REFLECT_TYPE, .owner = type_expression(c, base)});
}

Turns turns(Checker *c, const Node *loop) {
    const Node *iterable = required(loop, R_ITERABLE);
    const Node *pat = required(loop, R_PATTERN);
    const Reflected list = looped_list(c, iterable);
    if (list.kind == INVALID_REFLECTION) {
        return (Turns){0};
    }
    if (list.kind != REFLECT_FIELDS && list.kind != REFLECT_VARIANTS) {
        check_error(
            c, iterable,
            "a `comptime for` goes through the `fields` or the `variants` of a type, and in "
            "a struct through those of its parameters");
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
            turn->value.kind = REFLECT_VARIANT;
        }
        return (Turns){.first = turn, .count = 1, .is_known = true};
    }
    const size_t count = list_count(list);
    if (count > TURNS_MAX - c->body->turn_count) {
        too_many_turns(c, iterable);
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
            if (list.owner.kind == ENUM_TYPE) {
                turn->value.part.variant = &record_of(list.owner)->variants[i];
            }
        }
    }
    return (Turns){.first = first, .count = count, .is_known = true};
}

const char *piece_name(Checker *c, const Node *n, const MadeFor *turns) {
    if (asks(c, n, "name")) {
        const Node *base = required(n, R_BASE);
        const char *part =
            base->kind == N_NAME ? part_named(turns, token_text(c->syntax, base->first)) : NULL;
        if (part) {
            return part;
        }
        const Reflected of = read_reflected(c, required(n, R_BASE));
        if (of.kind == INVALID_REFLECTION) {
            return NULL;
        }
        if (of.kind == REFLECT_FIELD || of.kind == REFLECT_VARIANT) {
            return read_reflected(c, n).part.text;
        }
    }
    check_error(c, n,
                "the `${ }` of a name holds the `name` of a type's field or variant, as "
                "`${f.name}`");
    return NULL;
}

const char *made_name(Checker *c, const Node *n, const MadeFor *turns) {
    Buffer name = {.arena = c->arena};
    for (const Node *piece = child(n, R_PIECES); piece; piece = piece->next) {
        const char *text = piece->kind == N_NAME_TEXT ? token_text(c->syntax, piece->first)
                                                      : piece_name(c, piece, turns);
        if (!text) {
            return NULL;
        }
        write_string(&name, text);
    }
    const Text whole = {.data = name.data, .length = name.length};
    const char *text = copy_text(c->arena, whole);
    if (keyword(whole) != T_IDENT) {
        check_error(c, n,
                    COMBINE(c->arena, "the name put together here is `", text,
                            "`, which is the language's, and no field or function has it"));
        return NULL;
    }
    return text;
}

Expr *reflected_literal(Checker *c, const Node *n, Reflected of) {
    if (of.kind == REFLECT_TEXT) {
        const Type text = reference_to(c->arena, SHARED_REF, primitive("Str"));
        Expr *e = make_expr(c, n, LITERAL, text, NULL);
        e->value.text = (Text){.data = of.part.text, .length = strlen(of.part.text)};
        return e;
    }
    assert(of.kind == REFLECT_BOOL || of.kind == REFLECT_INDEX || of.kind == REFLECT_ID);
    const char *type = of.kind == REFLECT_BOOL ? "bool" : of.kind == REFLECT_ID ? "u64" : "usize";
    Expr *e = make_expr(c, n, LITERAL, primitive(type), NULL);
    e->value.bits = of.part.number;
    return e;
}
