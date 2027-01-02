#include "reflection.h"
#include "base/arena.h"
#include "comptime.h"
#include "construct.h"
#include "dispatch.h"
#include "expect.h"
#include "expr.h"
#include "fallible.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/constant.h"
#include "sema/resolve/loop_frame.h"
#include "sema/resolve/marker.h"
#include "sema/resolve/names.h"
#include "sema/resolve/path.h"
#include "sema/resolve/reflection.h"
#include "sema/resolve/type_read.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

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
                // `T.name()` calls a method. Only the query of a marker can reflect here.
                const Node *called = part->kind == N_GENERIC ? required(part, R_BASE) : part;
                if (called->kind == N_FIELD) {
                    const Text name = spelling(c->syntax, token_of(called, R_NAME));
                    if (equals(name, "attr") && parameter_field(c, called) &&
                        !bound_function(c, name)) {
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
const Turn *variant_call(Checker *c, const Node *call) {
    const Turn *turn = call->kind == N_CALL ? turn_named(c, required(call, R_CALLEE)) : NULL;
    return turn && turn->value.kind == REFLECT_VARIANT ? turn : NULL;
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
Type reflected_type(Checker *c, const Node *n) {
    const Reflected value = read_reflected(c, n);
    return value.kind == REFLECT_TYPE ? value.owner : unknown_type();
}
Expr *turns_block(Checker *c, const Node *n, const Node *loop) {
    const Turn *outer = c->turn;
    LoopFrame frame = {.kind = UNROLLED, .outer = c->frame};
    c->frame = &frame;
    const Turns list = turns(c, loop);
    Expr *block = list.is_known ? statements(c, n, NULL) : wrong_expr(c, n, NULL);
    Expr **tail = &block->first;
    for (size_t i = 0; i < list.count; ++i) {
        c->turn = &list.first[i];
        *tail = check_as(c, required(loop, R_BODY), expects(unit_type(), DISCARD));
        tail = &(*tail)->next;
    }
    c->turn = outer;
    c->frame = frame.outer;
    return block;
}
static Expr *counted(Checker *c, const Node *n, size_t count) {
    Expr *e = make_expr(c, n, LITERAL, primitive("usize"), NULL);
    e->value.bits = count;
    return e;
}

static const char *variant_name(Arena *arena, Type owner, const Variant *variant) {
    return variant ? COMBINE(arena, owner.name, ".", variant->name) : owner.name;
}

static Expr *payload_field(Checker *c, const Node *n, const Expr *payload, const char *name,
                           Span at) {
    const Variant *variant = payload->value.variant;
    for (const Expr *part = payload->first; part; part = part->next) {
        if (!strcmp(part->label->name, name)) {
            Binding *binding = part->value.binding;
            Expr *e = make_expr(c, n, BINDING, binding->type, NULL);
            e->value.binding = binding;
            return binds_loan(part) ? deref(c, n, e) : e;
        }
    }
    diagnose(c->syntax, (Problem){.span = at,
                                  .text = COMBINE(c->arena, "`",
                                                  variant_name(c->arena, payload->type, variant),
                                                  "` has no field `", name, "`")});
    return wrong_expr(c, n, NULL);
}
// All that a variant holds, which the name at `base` stands for. NULL where it stands for no such.
static const Expr *payload_named(Checker *c, const Node *base) {
    const Binding *binding =
        base->kind == N_NAME ? local_binding(c, token_text(c->syntax, base->first)) : NULL;
    return !binding || (c->function->constant && binding->function != c->function)
               ? NULL
               : binding->payload;
}

static Role role_before(NodeKind kind) {
    return kind == N_AWAIT ? R_VALUE : kind == N_CALL ? R_CALLEE : R_BASE;
}
// A copy of `n` whose member before its `( )`, its `< >` or its `.await` has the name `name`.
static Node *renamed(Arena *arena, const Node *n, const Token *name) {
    const size_t size = sizeof(Node) + n->count * sizeof(Field);
    Node *copy = arena_take(arena, 1, size);
    memcpy(copy, n, size);
    const bool is_member = n->kind == N_MADE_FIELD;
    if (is_member) {
        copy->kind = N_FIELD;
    }
    const Role role = is_member ? R_NAME : role_before(n->kind);
    for (size_t i = 0; i < copy->count; ++i) {
        Field *field = &copy->fields[i];
        if (field->role == role && is_member) {
            *field = (Field){.role = R_NAME, .kind = TOKEN, .value.token = name};
        } else if (field->role == role) {
            field->value.node = renamed(arena, field->value.node, name);
        }
    }
    return copy;
}
const Node *with_made_name(Checker *c, const Node *n) {
    const Node *member = n;
    if (member->kind == N_AWAIT) {
        member = required(member, R_VALUE);
    }
    if (member->kind == N_CALL) {
        member = required(member, R_CALLEE);
    }
    if (member->kind == N_GENERIC) {
        member = required(member, R_BASE);
    }
    if (member->kind != N_MADE_FIELD) {
        return n;
    }
    const Node *pieces = required(member, R_NAME);
    if (read_path(c, required(member, R_BASE)).kind == PATH_MODULE) {
        check_error(c, pieces,
                    "a name that is put together is a field's or a method's, and a module has "
                    "neither");
        return NULL;
    }
    const char *text = made_name(c, pieces);
    if (!text) {
        return NULL;
    }
    MadeToken *name = NEW(c->arena, MadeToken, 1);
    *name = (MadeToken){.token = {.kind = T_MADE, .span = span_of(pieces)}, .text = text};
    return renamed(c->arena, n, &name->token);
}

Expr *reflected_value(Checker *c, const Node *n) {
    const Token *name = token_of(n, R_NAME);
    if (name->kind == T_MADE) {
        const Expr *payload = payload_named(c, required(n, R_BASE));
        return payload ? payload_field(c, n, payload, token_text(c->syntax, name), name->span)
                       : NULL;
    }
    const Reflected value = read_reflected(c, n);
    switch (value.kind) {
    case NOT_REFLECTED:
        return NULL;
    case REFLECT_TEXT:
    case REFLECT_BOOL:
    case REFLECT_INDEX:
    case REFLECT_ID:
        return reflected_literal(c, n, value);
    case REFLECT_DEFAULT:
        return option_value(c, n, value.part.field->type,
                            value.part.field->fallback ? field_default(c, n, value) : NULL,
                            "`default` gives");
    case INVALID_REFLECTION:
        break;
    default:
        no_reflected_value(c, n, value);
        break;
    }
    return wrong_expr(c, n, NULL);
}

static const char *field_argument(Checker *c, const Node *arg) {
    const char *name = reflected_name(c, arg);
    if (name) {
        return name;
    }
    const Type text = reference_to(c->arena, SHARED_REF, primitive("Str"));
    const Expr *value = check_expr(c, arg, text);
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
// `x.attr<X>()`, or in its parentheses, which `known_right` reports.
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
// Whether what `n` asks, a call of a function that the compiler answers, stands in `< >`, or the
// error.
static bool known_right(Checker *c, const Node *n, const Node *callee) {
    const Node *arg = child(n, R_ARGS);
    if (!arg) {
        return true;
    }
    check_error(c, n,
                COMBINE(c->arena, "what is known as the program is compiled stands in `< >`: `",
                        token_text(c->syntax, token_of(callee, R_NAME)), "<",
                        copy_text(c->arena, span_text(c->syntax, span_of(arg))), ">()`"));
    return false;
}

static Expr *projection(Checker *c, const Node *n, Expr *value, const Member *field, Span at) {
    if (field->declaration && !check_field_visibility(c, value->type, field, at, IMPLICIT_FIELD)) {
        return wrong_expr(c, n, NULL);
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
        return wrong_expr(c, n, NULL);
    }
    value = owner_of_fields(c, value);
    const Member *field = member_of(value->type, name);
    if (!field) {
        check_error(c, arg,
                    COMBINE(c->arena, "`", value->type.name, "` has no field `", name, "`"));
        return wrong_expr(c, n, NULL);
    }
    return projection(c, n, value, field, span_of(arg));
}

static Expr *marker_call(Checker *c, const Node *n, const Node *callee, const Node *arg) {
    const Node *base = required(callee, R_BASE);
    const Reflected target = read_reflected(c, base);
    const Token *id = token_of(callee, R_NAME);
    if ((target.kind != REFLECT_TYPE && target.kind != REFLECT_FIELD &&
         target.kind != REFLECT_VARIANT) ||
        target.owner.kind == UNKNOWN ||
        (target.kind == REFLECT_TYPE && bound_method(c, target.owner, id))) {
        return NULL;
    }
    if (!known_right(c, n, callee)) {
        return wrong_expr(c, n, NULL);
    }
    Type type = type_expression(c, arg);
    if (type.kind != UNKNOWN) {
        bool unread = false;
        Constant *value = attached(c, target, type, n, &unread);
        if (!unread) {
            return option_value(c, n, type, value ? computed(c, value, n) : NULL, "`attr` gives");
        }
    }
    return wrong_expr(c, n, NULL);
}

Expr *reflected_call(Checker *c, const Node *n, const Node *callee) {
    if (token_of(callee, R_NAME)->kind == T_MADE) {
        return NULL;
    }
    const Node *base = required(callee, R_BASE);
    const bool plain = required(n, R_CALLEE)->kind != N_GENERIC;
    if (plain && !child(n, R_ARGS) && asks(c, callee, "len")) {
        const Reflected list = read_reflected(c, base);
        if (list.kind == REFLECT_FIELDS || list.kind == REFLECT_VARIANTS) {
            return counted(c, n, list_count(list));
        }
        if (list.kind == INVALID_REFLECTION) {
            return wrong_expr(c, n, NULL);
        }
        return NULL;
    }
    const Node *arg = asked_for(n);
    if (!arg) {
        return NULL;
    }
    if (asks(c, callee, "attr")) {
        return marker_call(c, n, callee, arg);
    }
    if (!asks(c, callee, "field")) {
        return NULL;
    }
    const Expr *payload = payload_named(c, base);
    if (!payload) {
        return NULL;
    }
    const char *name = known_right(c, n, callee) ? field_argument(c, arg) : NULL;
    return name ? payload_field(c, n, payload, name, span_of(arg)) : wrong_expr(c, n, NULL);
}
