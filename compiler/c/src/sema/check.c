#include "callable.h"
#include "comptime.h"
#include "condition.h"
#include "dynamic.h"
#include "effects.h"
#include "entry.h"
#include "float.h"
#include "inference.h"
#include "instance.h"
#include "layout_order.h"
#include "names.h"
#include "reflection.h"
#include "regions.h"
#include "traits.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static const Type unit = {.kind = UNIT, .bits = 0, .name = "()"},
                  never = {.kind = NEVER, .bits = 0, .name = "Never"},
                  character = {.kind = CHARACTER, .bits = 32, .name = "char"},
                  boolean = {.kind = BOOLEAN, .bits = 1, .name = "bool"},
                  unknown = {.kind = UNKNOWN, .bits = 0, .name = "?"};
static const char *text(Checker *c, const Token *at) {
    return copy_text(c->arena, spelling(c->syntax, at));
}
void check_error(Checker *c, const Node *n, const char *message) {
    diagnose(c->syntax, (Problem){.span = span_of(n), .text = message});
}
static void named(Checker *c, const Token *at, const char *reason) {
    diagnose(c->syntax,
             (Problem){.span = at->span, .text = combine(c->arena, "`", text(c, at), reason)});
}
static bool integer(Type type) {
    return type.kind == UNSIGNED || type.kind == SIGNED;
}
static bool numeric(Type type) {
    return integer(type) || type.kind == FLOAT || unbound_number(type);
}

const char *declared_name(Type type) {
    return record_if_any(type) && named_record(type)->item && !record_of(type)->derived
               ? named_record(type)->item->name
               : type.name;
}
const Member *find_member(Checker *c, Type type, const Token *at) {
    const char *name = text(c, at);
    if (is_closure(type)) {
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(c->arena, "a closure has no field `", name, "`")});
        return NULL;
    }
    if (record_if_any(type) && record_of(type)->invalid_fields) {
        return NULL;
    }
    const Member *field = member_of(type, name);
    if (field && field->declaration) {
        note_use(c->module, at, named_record(type)->item->module, field->at);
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
            return text(c, id->first);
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
    return text(c, token_of(n, R_NAME));
}
void duplicate_field(Checker *c, Span at, const char *name) {
    diagnose(c->syntax,
             (Problem){.span = at,
                       .text = combine(c->arena, "the field `", name, "` is written twice")});
}
static Expr *check_expr(Checker *c, const Node *n, Type want) {
    return check_as(c, n, want, GIVEN);
}
static int member_order(const void *a, const void *b) {
    const Member *left = a, *right = b;
    const int order = strcmp(left->name, right->name);
    if (order) {
        return order;
    }
    return (left->index > right->index) - (left->index < right->index);
}
static Type tuple(Checker *c, const Node *n, Expr *value, Type want) {
    const Node *fields = child(n, R_FIELDS);
    const size_t total = node_count(fields);
    Member *items = NEW(c->arena, Member, total);
    Expr **expressions = value ? (Expr **)NEW(c->arena, Expr *, total) : NULL;
    size_t length = 0;
    Expr **tail = value ? &value->first : NULL;
    const bool invalid = c->invalid_hint;
    const bool indirect = c->indirect;
    c->invalid_hint = false;
    c->indirect = false;
    for (const Node *field = fields; field; field = field->next) {
        const char *name = field_name(c, field);
        if (!name) {
            if (field->kind == N_COMPTIME) {
                (void)expand_list(c, field, R_FIELDS);
            }
            continue;
        }
        Member *m = &items[length];
        *m = (Member){.name = name, .at = field->first, .index = length};
        const Node *element = required(field, R_VALUE);
        if (value) {
            const Member *hint = member_of(want, name);
            Expr *item = check_expr(c, element, hint ? hint->type : unknown);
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
    c->indirect = indirect;
    if (!length) {
        return unknown;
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
        return unknown;
    }
    return tuple_type(c->arena, items, length);
}
static Type type_path(Checker *c, Type root, const Node *path) {
    if (path->kind == N_NAME) {
        return root;
    }
    const Type left = type_path(c, root, required(path, R_BASE));
    return left.kind == UNKNOWN ? unknown : associated_type(c, left, path);
}

static Type any_size_behind(Checker *c, const Node *n, TypeKind outer);

// One past the limit is unknown from here on, so no walk of a type meets one.
static Type behind(Checker *c, const Node *n, TypeKind outer) {
    const Type type = any_size_behind(c, n, outer);
    if (type.nested >= TYPE_LIMIT) {
        check_error(c, n, "this type is written with more than 65536 types");
        return unknown;
    }
    return type;
}
static Type any_size_behind(Checker *c, const Node *n, TypeKind outer) {
    if (!n) {
        return unknown;
    }
    if (c->turn) {
        const Node *of = n->kind == N_BRACKET ? required(n, R_BASE) : n;
        const Node *root = of;
        while (root->kind == N_FIELD) {
            root = required(root, R_BASE);
        }
        if (turn_named(c, root)) {
            const Reflected found = read_reflected(c, of);
            if (found.kind == REFLECT_TYPE && of == n) {
                return found.owner;
            }
            if (found.kind != INVALID_REFLECTION) {
                check_error(c, n, of == n ? "expected a type" : "this takes no generic arguments");
            }
            return unknown;
        }
    }
    if (n->kind == N_FN_TYPE) {
        return function_type(c, n);
    }
    if (n->kind == N_DYN) {
        return dynamic_type(c, n, outer);
    }
    if (n->kind == N_TUPLE) {
        return tuple(c, n, NULL, unknown);
    }
    if (n->kind == N_UNIT) {
        return unit;
    }
    if (n->kind == N_ARRAY ||
        ((n->kind == N_NAME || (n->kind == N_BRACKET && required(n, R_BASE)->kind == N_NAME)) &&
         equals(spelling(c->syntax, n->first), "Array"))) {
        return read_array(c, n);
    }
    if (n->kind == N_PAREN) {
        return behind(c, required(n, R_INNER), outer);
    }
    if (n->kind == N_UNARY) {
        const Tag op = tag_of(n, R_OP);
        if (op == V_REF || op == V_REF_MUT || op == V_DEREF || op == V_DEREF_MUT) {
            const TypeKind kind = op == V_REF       ? SHARED_REF
                                  : op == V_REF_MUT ? MUT_REF
                                  : op == V_DEREF   ? RAW_PTR
                                                    : MUT_PTR;
            const bool indirect = c->indirect;
            c->indirect = true;
            const Type target = behind(c, required(n, R_OPERAND), kind);
            c->indirect = indirect;
            return reference_to(c->arena, kind, target);
        }
    }
    if (n->kind == N_NAME) {
        const char *name = text(c, n->first);
        if (!strcmp(name, "Self")) {
            if (c->function && c->function->effect_owner) {
                check_error(c, n,
                            "an `impl` block of an effect has no `Self`: a function that takes one "
                            "is an operation, which the effect declares");
                return unknown;
            }
            if (c->function && c->function->owner.name) {
                return c->function->owner;
            }
            if (c->generics.count && c->generics.params[0]->node->kind == N_TRAIT) {
                return c->generics.args[0].type;
            }
            check_error(c, n, "`Self` is the type of an `impl` block, and this is in none");
            return unknown;
        }
        const Parameter *param = parameter_named(c->generics, name);
        if (param) {
            if (param->node->kind != N_TYPE_PARAM) {
                check_error(c, n, "expected a type");
                return unknown;
            }
            return c->generics.args[param->index].type;
        }
        const Type type = primitive(name);
        if (type.kind != UNKNOWN && !item_named(c->module, name)) {
            return type;
        }
    } else if (n->kind != N_FIELD && n->kind != N_BRACKET) {
        check_error(c, n, "expected a type");
        return unknown;
    }
    const Node *base = n->kind == N_BRACKET ? required(n, R_BASE) : n;
    if (base->kind != N_NAME && base->kind != N_FIELD) {
        check_error(c, base, "expected a type");
        return unknown;
    }
    if (n->kind == N_BRACKET && base->kind == N_NAME) {
        const char *name = text(c, base->first);
        if (!strcmp(name, "Self") && (!c->function || !c->function->owner.name)) {
            return type_expression(c, base);
        }
        if (primitive(name).kind != UNKNOWN || !strcmp(name, "Self") ||
            parameter_named(c->generics, name)) {
            check_error(c, n, "this takes no generic arguments");
            return unknown;
        }
    }
    if (base->kind == N_FIELD) {
        const Node *root = base;
        while (root->kind == N_FIELD) {
            root = required(root, R_BASE);
        }
        if (root->kind == N_NAME) {
            const char *id = text(c, root->first);
            if (!strcmp(id, "Self")) {
                const Type owner = type_expression(c, root);
                return owner.kind == UNKNOWN ? unknown : type_path(c, owner, base);
            }
            const Parameter *param = parameter_named(c->generics, id);
            if (param && param->node->kind == N_TYPE_PARAM) {
                Type formal = {.kind = TYPE_PARAM, .data.parameter = param, .name = param->name};
                Type selected = type_path(c, formal, base);
                Type actual = c->generics.args[param->index].type;
                return same_type(formal, actual) ? selected
                                                 : substitute(c->arena, c->generics, selected);
            }
        }
    }
    if (base->kind == N_NAME && implicit_variant(spelling(c->syntax, base->first)) != LI_NONE) {
        check_error(c, n,
                    n->kind == N_BRACKET ? "this takes no generic arguments" : "expected a type");
        return unknown;
    }
    const Item *item = lookup_item(c->module, base);
    if (!item || !item->node) {
        return unknown;
    }
    if (type_name(item)) {
        check_exposure(c->module, base->last, c->exposure, item);
        return named_type(c, item, n);
    }
    if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
        check_exposure(c->module, base->last, c->exposure, item);
        return read_instance(c, item, n);
    }
    check_error(c, n, n->kind == N_BRACKET ? "this takes no generic arguments" : "expected a type");
    return unknown;
}
Type type_expression(Checker *c, const Node *n) {
    return behind(c, n, UNKNOWN);
}
Type read_type(Checker *c, const Node *n) {
    const Type type = type_expression(c, n);
    if (unsized(type) && type.kind != FUNCTION_TYPE) {
        check_error(
            c, n,
            combine(c->arena, "`", type.name,
                    "` has no size of its own, so it is held behind a reference or a pointer"));
        return unknown;
    }
    return type;
}
static void mismatch(Checker *c, const Node *n, Type want, const char *found) {
    const char *prefix = combine(c->arena, "expected ", type_phrase(c->arena, want), ", found ");
    check_error(c, n, combine(c->arena, prefix, found, ""));
}
bool require_type(Checker *c, const Node *n, Type want, Type actual) {
    if (actual.kind == UNKNOWN) {
        abandon_inference(resolve_type(c->arena, want));
        return true;
    }
    if (actual.kind == NEVER) {
        return true;
    }
    if (want.variable || actual.variable) {
        if (equate(want, actual)) {
            return true;
        }
        want = resolve_type(c->arena, want);
        actual = resolve_type(c->arena, actual);
        if (c->function && (unresolved_projection(want) || unresolved_projection(actual))) {
            delay_type(c, n, want, actual);
            return true;
        }
        if (unbound_number(want) || unbound_number(actual)) {
            mismatch(c, n, want, type_phrase(c->arena, actual));
            abandon_inference(actual);
            return false;
        }
        // A mismatch in a nested type already explains why its arguments have no type.
        if (want.kind != INFER_TYPE) {
            abandon_inference(want);
        }
        if (actual.kind != INFER_TYPE) {
            abandon_inference(actual);
        }
    }
    const Type target = without_reference(want);
    if (target.kind == FUNCTION_TYPE && signature_of(target)->result.kind == UNKNOWN) {
        return true;
    }
    if (unbound_number(want) || unbound_number(actual) || want.kind == UNKNOWN ||
        actual.kind == UNKNOWN || same_type(want, actual)) {
        return true;
    }
    type_mismatch(c, n, want, actual);
    return false;
}

void type_mismatch(Checker *c, const Node *n, Type want, Type actual) {
    if (is_closure(want) && is_closure(actual)) {
        check_error(c, n,
                    "this closure is not the one the other values are, and each is of a type "
                    "of its own: a place of the type `&fn` holds any");
        return;
    }
    if (!strcmp(want.name, actual.name)) {
        want.name = qualified_type(c->arena, c->checked, want, TYPE_DIAGNOSTIC);
        actual.name = qualified_type(c->arena, c->checked, actual, TYPE_DIAGNOSTIC);
        if (!strcmp(want.name, actual.name)) {
            mismatch(c, n, want,
                     "one that reads the same, of another `fn`: a reference that a `fn` type "
                     "writes is of each call alone, and one that a type parameter stands for is "
                     "the same at every call");
            return;
        }
    }
    const char *found = type_phrase(c->arena, actual);
    if (is_lang(actual, LI_FMT)) {
        found = combine(c->arena, found, ", whose text `String.from` makes", "");
    }
    mismatch(c, n, want, found);
}

size_t node_count(const Node *nodes) {
    size_t total = 0;
    for (const Node *n = nodes; n; n = n->next) {
        total++;
    }
    return total;
}
Expr *make_expr(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first) {
    Expr *e = NEW(c->arena, Expr, 1);
    *e = (Expr){.kind = kind, .type = type, .node = n, .first = first};
    return e;
}
Expr *statements(Checker *c, const Node *n, Expr *first) {
    Expr *block = make_expr(c, n, BLOCK, unit, first);
    block->value.statements_only = true;
    return block;
}
static unsigned digit_value(char ch) {
    if (ch >= '0' && ch <= '9') {
        return (unsigned)(ch - '0');
    }
    if (ch >= 'a' && ch <= 'f') {
        return (unsigned)(ch - 'a') + 10;
    }
    if (ch >= 'A' && ch <= 'F') {
        return (unsigned)(ch - 'A') + 10;
    }
    return 16;
}
typedef enum { POSITIVE, NEGATIVE } Sign;

typedef struct {
    Type suffix;
    Text digits;
    unsigned radix;
} Number;
static Number number(Checker *c, const Node *n) {
    Text digits = spelling(c->syntax, n->first);
    unsigned radix = 10;
    if (digits.length >= 2 && digits.data[0] == '0') {
        if (digits.data[1] == 'x') {
            radix = 16;
        }
        if (digits.data[1] == 'o') {
            radix = 8;
        }
        if (digits.data[1] == 'b') {
            radix = 2;
        }
    }
    if (radix != 10) {
        digits.data += 2;
        digits.length -= 2;
    }
    Type suffix = unknown;
    for (size_t i = digits.length; i > 0; i--) {
        if (digits.data[i - 1] != '_') {
            continue;
        }
        const char *rest = digits.data + i;
        if (*rest == 'i' || *rest == 'u' || (*rest == 'f' && radix == 10)) {
            suffix = primitive(copy_text(c->arena, (Text){rest, digits.length - i}));
            digits.length = i - 1;
        }
        break;
    }
    return (Number){suffix, digits, radix};
}
static bool integer_bits(Number number_value, Sign sign, Type type, uint64_t *bits) {
    const uint64_t mask = mask_of(type);
    const uint64_t limit = type.kind == SIGNED ? (mask >> 1U) + (sign == NEGATIVE ? 1U : 0U) : mask;
    uint64_t magnitude = 0;
    for (size_t i = 0; i < number_value.digits.length; ++i) {
        const char ch = number_value.digits.data[i];
        if (ch == '_') {
            continue;
        }
        const unsigned digit = digit_value(ch);
        if (digit > limit || magnitude > (limit - digit) / number_value.radix) {
            return false;
        }
        magnitude = magnitude * number_value.radix + digit;
    }
    if (type.kind == UNSIGNED && sign == NEGATIVE && magnitude) {
        return false;
    }
    *bits = sign == NEGATIVE ? (0 - magnitude) & mask : magnitude;
    return true;
}
bool read_integer(Checker *c, const Node *n, Type type, uint64_t *bits) {
    const bool negated = n->kind == N_UNARY && tag_of(n, R_OP) == V_NEG;
    const Node *num = negated ? required(n, R_OPERAND) : n;
    if (num->kind != N_INT) {
        return false;
    }
    const Number parsed = number(c, num);
    if (parsed.suffix.kind != UNKNOWN && !same_type(parsed.suffix, type)) {
        return false;
    }
    const Sign sign = negated ? NEGATIVE : POSITIVE;
    return integer_bits(parsed, sign, type, bits);
}
static Expr *literal(Checker *c, const Node *n, Type want, Expect expect, Sign sign) {
    const Node *token = sign == NEGATIVE ? required(n, R_OPERAND) : n;
    const Number parsed = number(c, token);
    const Type type = parsed.suffix.kind == UNKNOWN ? want : parsed.suffix;
    const bool floating = token->kind == N_FLOAT || parsed.suffix.kind == FLOAT;
    const Type inferred = floating ? (Type){.kind = UNBOUND_FLOAT, .bits = 0, .name = "a float"}
                                   : (Type){.kind = UNBOUND_INT, .bits = 0, .name = "an integer"};
    if (type.kind == UNKNOWN && c->invalid_hint) {
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    if (type.kind == UNKNOWN || (type.kind == UNIT && expect == DISCARD) || unbound_number(type)) {
        const Type pending = type.kind == inferred.kind ? type : number_variable(c, n, inferred);
        Expr *e = make_expr(c, n, LITERAL, pending, NULL);
        e->value.number.digits = parsed.digits;
        e->value.number.radix = parsed.radix;
        return e;
    }
    if (floating ? type.kind != FLOAT : !integer(type)) {
        mismatch(c, n, type, inferred.name);
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    Expr *e = make_expr(c, n, LITERAL, type, NULL);
    e->value.number.digits = parsed.digits;
    e->value.number.radix = parsed.radix;
    finish_number(c, e);
    return e;
}
void finish_number(Checker *c, Expr *e) {
    const Type type = e->type;
    const Node *n = e->node;
    const Sign sign = n->kind == N_UNARY ? NEGATIVE : POSITIVE;
    const Number parsed = {.digits = e->value.number.digits, .radix = e->value.number.radix};
    const bool floating = type.kind == FLOAT;
    e->value.bits = 0;
    bool fits = false;
    if (floating) {
        fits = parse_float(type.bits, parsed.digits, &e->value.bits);
        if (sign == NEGATIVE) {
            e->value.bits ^= UINT64_C(1) << (type.bits - 1);
        }
    } else {
        fits = integer_bits(parsed, sign, type, &e->value.bits);
    }
    if (!fits) {
        check_error(c, n, combine(c->arena, "this number does not fit `", type.name, "`"));
    }
}

typedef enum { FIXED_ARITY, VARARGS } Arity;
static bool argument_count(Checker *c, const Node *n, size_t arity, Arity mode) {
    const size_t actual = node_count(child(n, R_ARGS));
    if (actual == arity || (mode == VARARGS && actual > arity)) {
        return true;
    }
    Buffer msg = {.arena = c->arena};
    write_string(&msg, mode == VARARGS ? "expected at least " : "expected ");
    decimal(&msg, arity);
    write_string(&msg, arity == 1 ? " argument, found " : " arguments, found ");
    decimal(&msg, actual);
    repeat(&msg, 0, 1);
    check_error(c, n, msg.data);
    return false;
}
bool arguments(Checker *c, const Node *n, size_t arity) {
    return argument_count(c, n, arity, FIXED_ARITY);
}
static bool c_pointer(Type type) {
    if (is_lang(type, LI_OPTION) && named_record(type)->generics.count == 1) {
        type = named_record(type)->generics.args[0].type;
    }
    return pointer(type) && !unsized(*element_of(type));
}
bool c_scalar(Type type) {
    return numeric(type) || type.kind == BOOLEAN || c_pointer(type);
}
static void external_type(Checker *c, const Node *at, Type type) {
    if (type.kind != UNKNOWN && !c_scalar(type)) {
        check_error(c, at,
                    "an `extern` function takes and returns only numbers, `bool`, raw pointers, an "
                    "`extern fn`, an `Option` of one and a `@layout(c)` struct");
    }
}
static Expr *argument(Checker *c, const Node *n, Type type, Expect expect) {
    if (n->kind == N_COMPTIME) {
        check_error(c, n,
                    "a `comptime` block in parentheses holds the fields of a struct's or a "
                    "variant's value, and what a function takes has no names: a value picked by "
                    "one is put in parentheses of its own");
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    if (n->kind == N_LABELED) {
        check_error(c, n, "a call does not name its arguments");
        n = required(n, R_VALUE);
        type = unknown;
        expect = INVALID_HINT;
    }
    Expr *e = check_as(c, n, type, expect);
    if (expect == INVALID_HINT) {
        // Even a parameter of unknown type takes its argument by value.
        e = given(c, e, type, GIVEN);
    }
    if (e->kind == BORROW && e->type.kind == MUT_REF && e->node == e->first->node) {
        e->value.reserved = true;
    }
    return e;
}
Expr *builtin_expr(Checker *c, const Node *n, Builtin op, Type result, Expr *value) {
    Expr *e = make_expr(c, n, BUILTIN, result, value);
    e->value.operation.op = op;
    return e;
}
static Builtin method(Text name);
static Expr *failed_call(Checker *c, const Node *n) {
    for (const Node *arg = child(n, R_ARGS); arg; arg = arg->next) {
        if (arg->kind != N_COMPTIME && arg->kind != N_FIELD_VALUE) {
            const Node *value = arg->kind == N_LABELED ? required(arg, R_VALUE) : arg;
            (void)check_as(c, value, unknown, INVALID_HINT);
        }
    }
    return make_expr(c, n, CALL, unknown, NULL);
}
static Expr *no_method(Checker *c, const Node *n, Type type, const Token *at) {
    const Member *field = member_of(type, text(c, at));
    if (field && (field->type.kind == FUNCTION_TYPE ||
                  (reference(field->type) && element_of(field->type)->kind == FUNCTION_TYPE))) {
        const char *head =
            combine(c->arena, "`", field->name, "` is a field, which is called as `(value.");
        diagnose(c->syntax,
                 (Problem){.span = at->span, .text = combine(c->arena, head, field->name, ")()`")});
        return make_expr(c, n, CALL, unknown, NULL);
    }
    if (type.kind != UNKNOWN && !(type.kind == TYPE_PARAM && type_parameter(type)->invalid_bound) &&
        (!unbound_number(type) || method(spelling(c->syntax, at)) == BUILTIN_COUNT)) {
        const Record *record = record_if_any(type);
        const char *name = record && record->item ? record->item->name : type.name;
        const char *start = unbound_number(type)
                                ? combine(c->arena, type.name, " has no method `", "")
                                : combine(c->arena, "`", name, "` has no method `");
        diagnose(c->syntax,
                 (Problem){.span = at->span, .text = combine(c->arena, start, text(c, at), "`")});
    }
    return failed_call(c, n);
}
static Expr *conversion(Checker *c, const Node *n, const Node *base, Type to, Builtin op) {
    if (!arguments(c, n, 1)) {
        return make_expr(c, n, CALL, unknown, NULL);
    }
    const Node *arg = required(n, R_ARGS);
    Expr *value = argument(c, arg, unknown, GIVEN);
    const Type from = value->type;
    if (from.kind == UNKNOWN || from.kind == NEVER) {
        return value;
    }
    if (to.kind == CHARACTER) {
        if (!integer(from) && from.kind != UNBOUND_INT) {
            check_error(c, arg,
                        combine(c->arena,
                                "a `char` is made of its number, an integer, and this is ",
                                type_phrase(c->arena, from), ""));
        }
    } else if (from.kind == CHARACTER) {
        if (op != EXACT || strcmp(to.name, "u32") != 0) {
            check_error(c, arg, "a `char` becomes a number by `u32.from` alone");
        }
    } else if (op == WRAPPING &&
               (from.kind == FLOAT || from.kind == UNBOUND_FLOAT || to.kind == FLOAT)) {
        const bool target = to.kind == FLOAT;
        check_error(c, target ? base : arg,
                    combine(c->arena, "`wrapping_from` keeps the low bits of an integer, and ",
                            type_phrase(c->arena, target ? to : from), " is a float"));
    } else if (!numeric(from) && !unbound_number(from)) {
        check_error(c, arg,
                    combine(c->arena, "`from` converts a number, and this is ",
                            type_phrase(c->arena, from), ""));
    }
    if (op == FITS) {
        return checked_conversion(c, n, to, value);
    }
    return builtin_expr(c, n, op, to, value);
}
static Builtin method(Text name) {
    static const char *const methods[BUILTIN_COUNT] = {[EXACT] = "from",
                                                       [FITS] = "checked_from",
                                                       [WRAPPING] = "wrapping_from",
                                                       [WRAP_ADD] = "wrapping_add",
                                                       [WRAP_SUB] = "wrapping_sub",
                                                       [WRAP_MUL] = "wrapping_mul",
                                                       [COUNT_ONES] = "count_ones",
                                                       [LEADING_ZEROS] = "leading_zeros",
                                                       [TRAILING_ZEROS] = "trailing_zeros",
                                                       [SQUARE_ROOT] = "sqrt",
                                                       [FLOOR] = "floor",
                                                       [CEIL] = "ceil",
                                                       [TRUNC] = "trunc",
                                                       [MUL_ADD] = "mul_add"};
    for (size_t i = 0; i < BUILTIN_COUNT; ++i) {
        if (equals(name, methods[i])) {
            return (Builtin)i;
        }
    }
    return BUILTIN_COUNT;
}
static Checker signature_context(Checked *checked, Function *f) {
    return (Checker){.checked = checked,
                     .arena = checked->program->arena,
                     .module = f->module,
                     .syntax = &f->module->syntax,
                     .generics = f->generics,
                     .function = f};
}
static void function_bounds(Checker *c, Function *f) {
    const Node *n = f->node;
    const Tag outer = exposure_of_member(f);
    c->exposure = f->trait            ? tag_of(f->trait->item->node, R_VISIBILITY)
                  : n->kind == N_TEST ? V_PRIVATE
                                      : exposed_by(c->module, n, outer);
    if (f->generics.count == f->impl_count && child(n, R_GENERICS)) {
        const size_t before = c->syntax->error_count;
        f->generics = parameters(c, f->generics, n);
        c->generics = f->generics;
        read_bounds(c, f->generics, f->impl_count);
        f->invalid_signature = before != c->syntax->error_count;
    }
    if (!operation(f) && !f->effects.items && child(n, R_USES)) {
        const size_t before = c->syntax->error_count;
        read_effects(c, f);
        f->invalid_signature = f->invalid_signature || before != c->syntax->error_count;
    }
}

static void declare(Checker *c, Function *f);
void signature(Checked *checked, Function *f) {
    if (f->qualified) {
        return;
    }
    if (f->package->embedded && !f->trait) {
        enqueue(checked, f);
    }
    Checker c = signature_context(checked, f);
    check_hints(c.syntax, f->node);
    const size_t before = c.syntax->error_count;
    if (record_if_any(f->owner) && named_record(f->owner)->item) {
        const Item *item = named_record(f->owner)->item;
        (void)declared_type(&c, item, item->node);
    }
    declare(&c, f);
    f->invalid_signature =
        f->invalid_signature || before != c.syntax->error_count || f->result.kind == UNKNOWN;
    f->invalid = f->invalid_signature;
}
typedef struct {
    Expr *receiver;
    Type owner;
    Type want;
} CallSite;
static bool has_exit(const Node *n) {
    if (n->kind == N_CLOSURE) {
        return false;
    }
    if (n->kind == N_TRY || n->kind == N_FAIL || n->kind == N_RETURN) {
        return true;
    }
    for (size_t i = 0; i < n->count; i++) {
        const Field *field = &n->fields[i];
        if (field->kind == CHILD || field->kind == LIST) {
            for (const Node *child_node = field->value.node; child_node;
                 child_node = child_node->next) {
                if (has_exit(child_node)) {
                    return true;
                }
                if (field->kind == CHILD) {
                    break;
                }
            }
        }
    }
    return false;
}
// Of a call of a trait's function on a parameter or a `dyn`, the arguments that its bound states,
// where one alone is by that trait: of several the call's own say which is meant.
static void bound_arguments(const Trait *trait, Generics g) {
    const Type self = g.args[0].type;
    const Bound *stated = NULL;
    for (const Bound *b = self.kind == TYPE_PARAM ? type_parameter(self)->bounds
                                                  : bound_if_any(self);
         b; b = b->next) {
        if (b->trait == trait) {
            if (stated) {
                return;
            }
            stated = b;
        }
    }
    for (size_t i = 1; stated && i < stated->args.count; ++i) {
        g.args[i] = stated->args.args[i];
    }
}
static Expr *invoke(Checker *c, const Node *n, Function *f, CallSite site) {
    signature(c->checked, f);
    if (f->trait && f->trait->lang == LI_DESTROY) {
        check_error(c, n,
                    "a destructor is not called by its name: it runs where the value ends, as at "
                    "`.drop()`");
    }
    if (f->intrinsic == NOT_IMPLEMENTED) {
        warn_unimplemented(c->module, n);
    }
    Expr *receiver = site.receiver;
    const Type want = site.want;
    if (tag_of(f->node, R_SAFETY) == V_UNSAFE && !c->in_unsafe) {
        check_error(c, n, "an `unsafe fn` is called in an `unsafe` block");
    }
    const size_t start = receiver ? 1 : 0;
    const Arity mode = token_of(f->node, R_VARIADIC) ? VARARGS : FIXED_ARITY;
    const size_t written = f->arity - f->effects.passed;
    if (receiver && (written < start || !has_receiver(f))) {
        c->function->invalid = true;
        return failed_call(c, n);
    }
    if (!f->result.name || f->unread_signature) {
        return failed_call(c, n);
    }
    const Node *callee = required(n, R_CALLEE);
    const Node *id = callee->kind == N_BRACKET ? required(callee, R_BASE) : callee;
    Generics g = fresh_arguments(c->arena, f->generics);
    if ((f->trait || f->owner.kind == TYPE_PARAM) && site.owner.kind != UNKNOWN &&
        (!receiver || f->params[0].type.kind == UNKNOWN)) {
        infer(g, f->owner, site.owner);
    }
    if (id->kind == N_FIELD && !receiver && f->owner.name && !f->trait) {
        const Node *base = required(id, R_BASE);
        const char *name =
            record_if_any(f->owner) ? named_record(f->owner)->item->name : text(c, base->first);
        if (base->kind == N_BRACKET && record_if_any(f->owner)) {
            site.owner = infer_instance(c, base, named_record(f->owner)->item->value.record);
            if (site.owner.kind == UNKNOWN) {
                return failed_call(c, n);
            }
        } else if (base->kind == N_BRACKET && site.owner.kind != ARRAY_TYPE &&
                   !read_arguments(c, base, name, g, 0, f->impl_count)) {
            return make_expr(c, n, CALL, unknown, NULL);
        }
        if (base->kind == N_NAME && equals(spelling(c->syntax, base->first), "Self")) {
            infer(g, f->owner, c->function->owner);
        } else if ((site.owner.kind == ARRAY_TYPE && element_if_any(site.owner)) ||
                   (record_if_any(site.owner) && named_record(site.owner)->item &&
                    record_if_any(site.owner) != named_record(site.owner)->item->value.record)) {
            infer(g, f->owner, site.owner);
        }
    }
    if (callee->kind == N_BRACKET) {
        if (!read_arguments(c, callee, f->name, g, f->impl_count,
                            g.count - f->impl_count - f->effects.direct)) {
            return make_expr(c, n, CALL, unknown, NULL);
        }
    }
    const bool arity_matches = argument_count(c, n, written - start, mode);
    if (receiver) {
        infer(g, f->params[0].type, receiver->type);
    }
    if (id->kind == N_FIELD && !f->trait && record_if_any(f->owner) && record_if_any(site.owner) &&
        named_record(site.owner)->item &&
        (receiver || record_if_any(site.owner) != named_record(site.owner)->item->value.record ||
         required(id, R_BASE)->kind == N_BRACKET ||
         equals(spelling(c->syntax, id->first), "Self")) &&
        !accepts_owner(c, token_of(id, R_NAME), f, site.owner, g)) {
        return make_expr(c, n, CALL, unknown, NULL);
    }
    if (f->trait) {
        bound_arguments(f->trait, g);
    }
    // Of a call with too few or too many arguments, what they give says nothing of its result.
    const Generics stated = arity_matches ? g : substitute_arguments(c->arena, (Generics){0}, g);
    // A closure without an exit can state its own result before the call's result is matched.
    size_t arg_index = start;
    for (const Node *arg = child(n, R_ARGS); arg && arg_index < written && !inferred(g);
         arg = arg->next, ++arg_index) {
        Type pattern = f->params[arg_index].type;
        if (reference(pattern)) {
            pattern = *element_of(pattern);
        }
        if (arg->kind != N_CLOSURE || pattern.kind != FUNCTION_TYPE) {
            continue;
        }
        const Type ret = signature_of(pattern)->result;
        if (ret.kind == TYPE_PARAM && argument_for(g, parameter_if_any(ret)) &&
            !has_exit(required(arg, R_BODY))) {
            const size_t at = type_parameter(ret)->index;
            Generics result = {.params = &g.params[at], .count = 1, .args = &g.args[at]};
            (void)infer_missing(c, callee, result);
        }
    }
    const Type box = boxed_type(want);
    const Type held = boxed_type(f->result);
    const bool bare_array =
        !receiver && site.owner.kind == ARRAY_TYPE && !element_if_any(site.owner);
    if (bare_array && arity_matches) {
        Generics owner = g;
        owner.count = f->impl_count;
        (void)infer_missing(c, required(id, R_BASE), owner);
    } else if (!(unsized(box) && held.kind == TYPE_PARAM && !type_parameter(held)->unsized) &&
               (want.kind != UNIT || f->result.kind != TYPE_PARAM) &&
               (want.kind != ARRAY_TYPE || f->result.kind != ARRAY_TYPE)) {
        infer(g, f->result, want);
    }
    size_t index = start;
    for (const Node *a = child(n, R_ARGS); a && index < written && !inferred(g); a = a->next) {
        const Type pattern = f->params[index++].type;
        infer_from_expr(c, g, pattern, a);
        if ((reference(pattern) ? element_of(pattern)->kind : pattern.kind) == FUNCTION_TYPE) {
            break;
        }
    }
    const Node *inference_site = f->owner.name || f->trait ? n : callee;
    if (arity_matches && !inferred(g) && !f->invalid_signature && !c->invalid_hint) {
        if (!receiver && f->impl_count && !f->trait && id->kind == N_FIELD) {
            Generics owner = g;
            owner.count = f->impl_count;
            (void)infer_missing(c, required(id, R_BASE), owner);
        }
        Generics visible = g;
        visible.count -= f->effects.direct;
        (void)infer_missing(c, inference_site, visible);
    }
    bool valid_arguments = true;
    Expr *e = make_expr(c, n, CALL, unknown, receiver);
    Expr **tail = receiver ? &receiver->next : &e->first;
    index = start;
    for (const Node *a = child(n, R_ARGS); a; a = a->next) {
        if (index < written) {
            const Type pattern = f->params[index++].type;
            const Type expected = substitute(c->arena, g, pattern);
            if (pattern.kind == UNKNOWN ||
                (expected.kind == INFER_TYPE && resolve_type(c->arena, expected).kind == UNKNOWN)) {
                *tail = argument(c, a, unknown, INVALID_HINT);
            } else if (box.kind == FUNCTION_TYPE &&
                       (expected.kind == UNKNOWN || expected.kind == INFER_TYPE) &&
                       same_type(pattern, held)) {
                Checker boxed = *c;
                boxed.boxed_arg = a;
                boxed.boxed_fn = box;
                *tail = argument(&boxed, a, expected, GIVEN);
                c->history = boxed.history;
            } else {
                *tail = argument(c, a, expected, GIVEN);
            }
            if ((*tail)->type.kind == UNKNOWN) {
                if (pattern.kind != UNKNOWN && depends_on_arguments(pattern)) {
                    valid_arguments = false;
                }
            } else {
                infer(g, pattern, (*tail)->type);
                if ((*tail)->type.variable && inferred(g)) {
                    (void)equate(substitute(c->arena, g, pattern), (*tail)->type);
                }
            }
        } else if (mode == FIXED_ARITY) {
            *tail = argument(c, a, unknown, INVALID_HINT);
        } else {
            *tail = argument(c, a, unknown, GIVEN);
            const Type extra = (*tail)->type;
            if (extra.kind != UNKNOWN && !unbound_number(extra) &&
                !(integer(extra) && (extra.bits == 32 || extra.bits == 64)) &&
                !(extra.kind == FLOAT && extra.bits == 64) && !c_pointer(extra)) {
                check_error(c, (*tail)->node,
                            combine(c->arena,
                                    "an argument past `...` is an `i32`, `u32`, `i64`, `u64`, "
                                    "`isize`, `usize`, `f64`, a raw pointer, an `extern fn` or an "
                                    "`Option` of one, not `",
                                    extra.name, "`"));
            }
        }
        tail = &(*tail)->next;
    }
    if (want.kind == UNIT && f->result.kind == TYPE_PARAM) {
        infer(g, f->result, want);
    }
    if (!arity_matches || !pass_effects(c, n, f, g, tail)) {
        e->type = substitute(c->arena, stated, f->result);
        return e;
    }
    if (bare_array && !valid_arguments) {
        if (!depends_on_arguments(f->result)) {
            e->type = f->result;
        }
        return e;
    }
    if ((inferred(g) || (valid_arguments && !c->invalid_hint)) &&
        infer_missing(c, inference_site, g)) {
        if (open_argument(g)) {
            g = substitute_arguments(c->arena, (Generics){0}, g);
        }
        if (!open_argument(g) && valid_arguments) {
            (void)check_bounds(c, n, f, g);
        }
        e->value.callee = function_instance(c->arena, f, g);
        e->type = e->value.callee->result;
        if (f->trait) {
            (void)resolve_method(c->arena, e->value.callee);
        }
    } else {
        for (const Expr *arg = e->first; arg; arg = arg->next) {
            abandon_inference(arg->type);
        }
    }
    return e;
}

// A specialized impl infers its parameters from its header. Its receiver
// is lent again until those variables have settled.
static bool inferred_receiver(const Function *f) {
    if (!f->impl_count || !record_if_any(f->owner)) {
        return false;
    }
    Generics g = named_record(f->owner)->generics;
    for (size_t i = 0; i < g.count; ++i) {
        const Argument arg = g.args[i];
        const Parameter *p = arg.type.kind == TYPE_PARAM ? parameter_if_any(arg.type) : arg.symbol;
        if (!p || p->index != i) {
            return true;
        }
    }
    return false;
}
static Expr *call_method(Checker *c, const Node *n, Function *f, const Token *at, CallSite site) {
    Expr *base = site.receiver;
    signature(c->checked, f);
    if (is_effect(f->trait)) {
        (void)hold_effect(c, n, f, f->trait);
    }
    if (!f->trait || is_effect(f->trait)) {
        if (!check_visibility(c->module, at, f->module, f->node, token_of(f->node, R_NAME))) {
            return failed_call(c, n);
        }
        check_available(c->module, at, f->module, f->node);
    } else {
        note_use(c->module, at, f->module, token_of(f->node, R_NAME));
    }
    if (!f->result.name || f->unread_signature) {
        return make_expr(c, n, CALL, unknown, NULL);
    }
    if (base) {
        if (!has_receiver(f)) {
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = combine(
                                   c->arena, "`", text(c, at),
                                   "` takes no `self`: it is called on the type, and on no value"),
                               .note_file = &f->module->syntax.file,
                               .note_span = token_of(f->node, R_NAME)->span,
                               .note = "declared here"});
            return make_expr(c, n, CALL, unknown, NULL);
        }
        const Type self = f->params[0].type;
        Type owner = without_reference(base->type);
        site.owner = owner;
        if (owner.kind == DYN_TYPE && !reference(self)) {
            check_error(c, base->node,
                        combine(c->arena, "`", owner.name,
                                "` is reached through a reference alone, and a function that takes "
                                "`self` by value is not called through one"));
            return make_expr(c, n, CALL, unknown, NULL);
        }
        if (self.kind != SHARED_REF || base->type.kind != SHARED_REF ||
            reference(*element_of(base->type)) || inferred_receiver(f)) {
            base = auto_deref(c, base);
            if (reference(self)) {
                base = borrow(c, base->node, base, self.kind);
                base->value.reserved = self.kind == MUT_REF;
            } else {
                base = given(c, base, self, RETURNED);
            }
        }
    }
    site.receiver = base;
    return invoke(c, n, f, site);
}
static Expr *type_method(Checker *c, const Node *n, Type owner, const Token *at, Type want) {
    Function *f = bound_method(c, owner, at);
    if (f) {
        return call_method(c, n, f, at, (CallSite){.owner = owner, .want = want});
    }
    f = method_named(c->checked, owner, text(c, at));
    if (!f && (numeric(owner) || owner.kind == CHARACTER)) {
        const Builtin op = method(spelling(c->syntax, at));
        if (op == EXACT || op == FITS || (op == WRAPPING && owner.kind != CHARACTER)) {
            const Node *callee = required(n, R_CALLEE);
            return conversion(c, n, required(callee, R_BASE), owner, op);
        }
    }
    if (!f || !visible_from(c->module, f->module, f->node)) {
        const Node *callee = required(n, R_CALLEE);
        const Node *id = callee->kind == N_BRACKET ? required(callee, R_BASE) : callee;
        const size_t before = c->syntax->error_count;
        Function *method = trait_method_of_type(c, &owner, required(id, R_BASE), at);
        if (method) {
            f = method;
        } else if (owner.variable) {
            abandon_inference(owner);
            if (before != c->syntax->error_count) {
                return failed_call(c, n);
            }
        }
    }
    return f ? call_method(c, n, f, at, (CallSite){.owner = owner, .want = want})
             : no_method(c, n, owner, at);
}

static Expr *record_method(Checker *c, const Node *n, const Node *base, const Item *item,
                           const Token *at, Type want) {
    Type owner = declared_type(c, item, base);
    if (owner.kind != UNKNOWN && !associated_item(c->checked, owner, text(c, at))) {
        owner = infer_instance(c, base, item->value.record);
    }
    return owner.kind == UNKNOWN ? failed_call(c, n) : type_method(c, n, owner, at, want);
}
static Type receiver_type(Type type) {
    while (reference(type)) {
        assert(element_if_any(type));
        type = *element_of(type);
    }
    return type;
}
static Type named_owner(Checker *c, const Item *item, const Node *base) {
    assert(item);
    const Type type = named_type(c, item, base);
    if (type.kind == STRUCT_TYPE || type.kind == ENUM_TYPE || type.kind == UNKNOWN ||
        type.kind == ARRAY_TYPE || type.kind == BOOLEAN || type.kind == CHARACTER ||
        type.kind == STR_TYPE || numeric(type)) {
        return type;
    }
    const char *prefix = combine(c->arena, "`", item->name, "` names `");
    check_error(c, base,
                combine(c->arena, prefix, type.name,
                        "`, which is no struct and no enum: a value of it is written with no name, "
                        "and it has no functions"));
    return unknown;
}
static Expr *method_call(Checker *c, const Node *n, const Node *callee, Type want) {
    const Node *base = required(callee, R_BASE);
    const Token *at = token_of(callee, R_NAME);
    const Text name = spelling(c->syntax, at);
    const bool drop = equals(name, "drop");
    if (drop || equals(name, "move")) {
        if (base->kind == N_NAME) {
            const char *id = text(c, base->first);
            const Item *module = item_named(c->module, id);
            if (module && module->node && module->node->kind == N_FILE && !local_binding(c, id)) {
                return NULL;
            }
        }
        Expr *value = check_as(c, base, unknown, PLACE);
        (void)arguments(c, n, 0);
        if (value->type.kind == UNKNOWN) {
            return drop ? make_expr(c, n, DROP, unit, value)
                        : make_expr(c, n, TAKE, unknown, value);
        }
        if (drop && must_close(value->type)) {
            check_error(
                c, n,
                combine(
                    c->arena, "`", value->type.name,
                    "` is must-close: it ends by being closed, and `.drop()` does not close it"));
            value->type = unknown;
        } else if (array_place(value)) {
            check_error(c, value->node, "a value of an array is not ended by itself: the array is");
            value->type = unknown;
        } else if (behind_reference(value)) {
            check_error(c, value->node,
                        "`.move()` and `.drop()` end a place, and this one is behind a reference");
            value->type = unknown;
        } else if (cannot_take(c, value)) {
            value->type = unknown;
        } else if (is_place(value)) {
            value = make_expr(c, value->node, TAKE, value->type, value);
        } else if (!drop) {
            check_error(c, base, "this value is in no place, and is given away without `.move()`");
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
        return drop ? make_expr(c, n, DROP, unit, value) : value;
    }
    const Node *root = base->kind == N_BRACKET ? required(base, R_BASE) : base;
    const Item *head = path_item(c->module, root);
    if (((head && head->node->kind == N_FN) ||
         (base->kind == N_NAME && equals(spelling(c->syntax, base->first), "Never"))) &&
        !local_binding(c, text(c, root->first)) && !turn_named(c, root)) {
        const char *path = copy_text(c->arena, span_text(c->syntax, span_of(base)));
        check_error(
            c, base,
            combine(c->arena, "`", path,
                    "` has nothing that is named after it, as a module, a struct, an enum, a "
                    "trait or an effect has"));
        return failed_call(c, n);
    }
    Expr *reflected = reflected_call(c, n, callee);
    if (reflected) {
        return reflected;
    }
    if (c->turn && turn_named(c, base)) {
        const Type owner = reflected_type(c, base);
        if (owner.kind != UNKNOWN) {
            return type_method(c, n, owner, at, want);
        }
    }
    const Builtin op = method(name);
    if (head && head->node->kind == N_EFFECT && !local_binding(c, text(c, root->first))) {
        if (root != base) {
            check_error(c, n, "this takes no generic arguments");
            return make_expr(c, n, CALL, unknown, NULL);
        }
        check_available(c->module, root->last, head->module, head->node);
        Trait *trait = head->value.trait;
        const char *member = text(c, at);
        Function *function = named_method(trait->functions, member);
        if (function) {
            return call_method(c, n, function, at, (CallSite){.want = want});
        }
        Function *operation_fn = method_of(trait, member);
        if (!operation_fn) {
            return no_method(c, n, (Type){.name = head->name, .kind = UNIT}, at);
        }
        signature(c->checked, operation_fn);
        note_use(c->module, at, operation_fn->module, token_of(operation_fn->node, R_NAME));
        check_visibility(c->module, at, operation_fn->module, operation_fn->node,
                         token_of(operation_fn->node, R_NAME));
        Expr *object = effect_receiver(c, n, operation_fn);
        if (!object) {
            c->function->invalid = true;
            return make_expr(c, n, CALL, operation_fn->result, NULL);
        }
        return invoke(c, n, operation_fn, (CallSite){.receiver = object, .want = want});
    }
    if (root->kind == N_NAME && equals(spelling(c->syntax, root->first), "Array")) {
        Type array = {.kind = ARRAY_TYPE, .name = "Array"};
        if (base->kind == N_BRACKET || !associated_item(c->checked, array, text(c, at))) {
            array = read_array(c, base);
            if (array.kind == UNKNOWN) {
                return failed_call(c, n);
            }
        }
        return type_method(c, n, array, at, want);
    }
    if (base->kind == N_BRACKET && required(base, R_BASE)->kind == N_NAME) {
        const char *id = text(c, base->first);
        const Item *item = item_named(c->module, id);
        if (primitive(id).kind != UNKNOWN && !local_binding(c, id)) {
            check_error(c, base, "this takes no generic arguments");
            return failed_call(c, n);
        }
        if (item && item->node && (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) &&
            !local_binding(c, id)) {
            return record_method(c, n, base, item, at, want);
        }
    }
    if (base->kind == N_NAME) {
        const char *id = text(c, base->first);
        const Item *u = item_named(c->module, id);
        if (u && u->node && u->node->kind == N_FILE && !local_binding(c, id)) {
            return NULL;
        }
        if (!local_binding(c, id) && !strcmp(id, "Self")) {
            if (!c->function->owner.name) {
                (void)type_expression(c, base);
                return failed_call(c, n);
            }
            if (!record_if_any(c->function->owner) && !c->function->trait &&
                !c->function->implementation) {
                check_error(c, base,
                            combine(c->arena, "`Self` is `", c->function->owner.name,
                                    "` here, and names a struct or an enum alone where a value is: "
                                    "the type is written itself"));
                return make_expr(c, n, CALL, unknown, NULL);
            }
            return type_method(c, n, c->function->owner, at, want);
        }
        const Parameter *p = parameter_named(c->generics, id);
        if (p && !local_binding(c, id) && p->node->kind == N_TYPE_PARAM) {
            return type_method(c, n, c->generics.args[p->index].type, at, want);
        }
        if (u && u->node && !local_binding(c, id)) {
            if (u->node->kind == N_TRAIT) {
                Function *f = method_of(u->value.trait, text(c, at));
                if (f) {
                    return call_method(c, n, f, at, (CallSite){.want = want});
                }
                const char *start = combine(c->arena, "`", id, "` has no method `");
                diagnose(c->syntax, (Problem){.span = at->span,
                                              .text = combine(c->arena, start, text(c, at), "`")});
                return failed_call(c, n);
            }
            if (u->node->kind == N_STRUCT || u->node->kind == N_ENUM) {
                return record_method(c, n, base, u, at, want);
            }
        }
        if (type_name(u) && !local_binding(c, id)) {
            const Type owner = named_owner(c, u, base);
            return owner.kind == UNKNOWN ? failed_call(c, n) : type_method(c, n, owner, at, want);
        }
        const Type to = primitive(id);
        if (to.kind != UNKNOWN && !local_binding(c, id)) {
            return type_method(c, n, to, at, want);
        }
    } else if (root->kind == N_FIELD && required(root, R_BASE)->kind == N_NAME) {
        const char *id = text(c, root->first);
        const Item *module = item_named(c->module, id);
        if (module && module->node && module->node->kind == N_FILE && !local_binding(c, id)) {
            const Item *item = lookup_item(c->module, root);
            if (type_name(item)) {
                const Type owner = named_owner(c, item, base);
                return owner.kind == UNKNOWN ? failed_call(c, n)
                                             : type_method(c, n, owner, at, want);
            }
            if (item && item->node &&
                (item->node->kind == N_STRUCT || item->node->kind == N_ENUM)) {
                return record_method(c, n, base, item, at, want);
            }
            if (!item) {
                return make_expr(c, n, CALL, unknown, NULL);
            }
        }
    }
    const bool floating = op >= SQUARE_ROOT && op <= MUL_ADD;
    const bool wrapping = op >= WRAP_ADD && op <= WRAP_MUL;
    const bool number_hint = (wrapping && integer(want)) || (floating && want.kind == FLOAT);
    const Type hint_type = number_hint && !reference(hint(c, base)) ? want : unknown;
    Expr *value = check_as(c, base, hint_type, PLACE);
    Type type = receiver_type(value->type);
    if (type.kind == INFER_TYPE) {
        type_needed(c, type, base);
        return failed_call(c, n);
    }
    for (size_t depth = 0;; depth++) {
        const size_t before = c->syntax->error_count;
        Function *fn = op == BUILTIN_COUNT ? receiver_method(c, type, at)
                                           : method_named(c->checked, type, text(c, at));
        if (before != c->syntax->error_count) {
            return failed_call(c, n);
        }
        if (fn) {
            return call_method(c, n, fn, at, (CallSite){.receiver = value, .want = want});
        }
        if (!is_lang(type, LI_BOX)) {
            break;
        }
        if (depth == 256) {
            check_error(c, base, "more than 256 nested boxes");
            return failed_call(c, n);
        }
        Expr *got = box_get(c, base, auto_deref(c, value));
        if (!got) {
            break;
        }
        value = got;
        type = receiver_type(value->type);
    }
    if (type.kind != UNKNOWN && equals(name, "field") && node_count(child(n, R_ARGS)) == 1) {
        return field_by_name(c, n, value);
    }
    if (possible_method(c, type, at)) {
        type_needed(c, type, base);
        return make_expr(c, n, CALL, unknown, NULL);
    }
    value = auto_deref(c, value);
    if (op == BUILTIN_COUNT || op == EXACT || op == WRAPPING || op == FITS ||
        (floating ? type.kind != FLOAT : !integer(type))) {
        return no_method(c, n, type, at);
    }
    if (!arguments(c, n, method_arity(op))) {
        return make_expr(c, n, CALL, unknown, NULL);
    }
    if (op >= COUNT_ONES && op <= TRAILING_ZEROS) {
        if (type.kind == SIGNED) {
            type = primitive(combine(c->arena, "u", type.name + 1, ""));
            value = builtin_expr(c, n, WRAPPING, type, value);
        }
        Expr *result = builtin_expr(c, n, op, type, value);
        return type.bits == 32 ? result : builtin_expr(c, n, WRAPPING, primitive("u32"), result);
    }
    Expr *tail = value;
    for (const Node *arg = child(n, R_ARGS); arg; arg = arg->next) {
        tail->next = argument(c, arg, type, GIVEN);
        tail = tail->next;
    }
    return builtin_expr(c, n, op, type, value);
}
static bool known_fields(Checker *c, const Node *at, Type type) {
    const Record *record = whole_record(type);
    if (!record || !record->derived) {
        return true;
    }
    if (depends_on_arguments(type)) {
        check_error(c, at,
                    combine(c->arena, "which fields `", type.name,
                            "` has is known once each of its arguments is"));
        return false;
    }
    if (record->state == READING) {
        diagnose(&record->item->module->syntax,
                 (Problem){.span = record->item->at->span,
                           .text = combine(c->arena, "which fields `", type.name,
                                           "` has hangs on its own fields")});
        return false;
    }
    return true;
}
static Expr *construct(Checker *c, const Node *n, Constructor ctor, Type want) {
    Type type = ctor.type;
    const Variant *variant = ctor.variant;
    Expr *value = make_expr(c, n, variant ? VARIANT : STRUCT, type, NULL);
    value->value.variant = variant;
    const Record *record = whole_record(type);
    if (!record) {
        if (type.kind != UNKNOWN) {
            check_error(c, ctor.base,
                        combine(c->arena, "`Self` is `", type.name,
                                "` here, and names a struct or an enum alone where a value is: the "
                                "type is written itself"));
            value->type = unknown;
        }
        return n->kind == N_CALL ? failed_call(c, n) : value;
    }
    const Node *callee = ctor.base;
    const size_t start = variant ? variant->start : 0;
    Generics g = fresh_arguments(c->arena, record->generics);
    const Node *at = !variant && n->kind == N_CALL ? n : callee;
    if (!read_arguments(c, at, record->item->name, g, 0, g.count)) {
        value->type = unknown;
        return value;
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
            value->type = unknown;
            return value;
        }
        type = record_instance(c->arena, record->item->value.record, g);
        value->type = type;
        record = whole_record(type);
        if (!known_fields(c, n, type)) {
            value->type = unknown;
            return value;
        }
    }
    if (record->invalid_fields && !variant) {
        for (const Node *arg = child(n, R_ARGS); arg; arg = arg->next) {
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
    const Expansion fields = expand_list(c, child(n, R_ARGS), R_FIELDS);
    if (variant && fields.turn != saved) {
        ctor.fields = REFLECTED_FIELDS;
    }
    for (Expansion it = fields; it.node && !inferred(g); advance(&it)) {
        if (!it.selected) {
            continue;
        }
        const Node *arg = it.node;
        c->turn = it.turn;
        const Member *m = NULL;
        if (ctor.fields == DECLARED_FIELDS && variant && variant->count == 1) {
            m = &record->members[start];
        } else if (arg->kind == N_LABELED) {
            const char *name = text(c, arg->first);
            m = variant ? variant_field(record, variant, name) : member_of(type, name);
        }
        if (m) {
            const Node *element =
                arg->kind == N_LABELED || arg->kind == N_FIELD_VALUE ? required(arg, R_VALUE) : arg;
            infer_from_expr(c, g, m->type, element);
        }
    }
    if (!variant || !variant->count || !c->function || c->invalid_hint) {
        infer(g, type, want);
    }
    if (!inferred(g) && c->function) {
        (void)infer_missing(c, n, g);
    }
    size_t *seen = NEW(c->arena, size_t, length);
    if (length) {
        memset(seen, 0, length * sizeof(*seen));
    }
    Expr **tail = &value->first;
    bool named = before_fields == c->syntax->error_count;
    Loop *outer = c->loop;
    for (Expansion it = fields; it.node; advance(&it)) {
        c->turn = it.turn;
        c->loop = it.turn == saved ? outer : NULL;
        const Node *arg = it.node;
        const Member *field = named_field(c, ctor, arg);
        const Node *item =
            arg->kind == N_LABELED || arg->kind == N_FIELD_VALUE ? required(arg, R_VALUE) : arg;
        if (!field) {
            if (item == arg ||
                (arg->kind == N_FIELD_VALUE && required(arg, R_NAME)->kind != N_NAME) ||
                (ctor.fields == DECLARED_FIELDS && variant && length == 1)) {
                named = false;
            } else {
                (void)check_as(c, item, unknown, INVALID_HINT);
            }
            continue;
        }
        if (seen[field->index - start] && seen[field->index - start] <= it.prefix) {
            duplicate_field(
                c, arg->kind == N_FIELD_VALUE ? span_of(required(arg, R_NAME)) : arg->first->span,
                field->name);
            (void)check_expr(c, item, substitute(c->arena, g, field->type));
            continue;
        }
        if (!it.selected) {
            (void)check_expr(c, item, substitute(c->arena, g, field->type));
            continue;
        }
        seen[field->index - start] = it.prefix + 1;
        const Type expected = substitute(c->arena, g, field->type);
        *tail = check_as(c, item, expected, expected.kind == UNKNOWN ? INVALID_HINT : GIVEN);
        infer(g, field->type, (*tail)->type);
        (*tail)->label = field;
        tail = &(*tail)->next;
    }
    c->turn = saved;
    c->loop = outer;
    if (named) {
        for (size_t i = 0; i < length; i++) {
            const Member *field = &record->members[start + i];
            if (!seen[i] && !field->fallback) {
                check_error(c, n, combine(c->arena, "the field `", field->name, "` is missing"));
            }
        }
    }
    if (g.count && (inferred(g) || (!c->invalid_hint && infer_missing(c, n, g)))) {
        value->type = record_instance(c->arena, record->item->value.record, g);
        if (variant && value->type.variable && want.kind == ENUM_TYPE) {
            const Type found = resolve_type(c->arena, value->type);
            if (found.kind != UNKNOWN && could_be(want, found) && equate(want, found)) {
                value->type = resolve_type(c->arena, found);
            }
        }
        g = named_record(value->type)->generics;
        if (!value->type.variable) {
            require_bounds(c, n, g);
        }
        for (size_t j = 0; j < g.count; j++) {
            (void)accepts_argument(c, n, record->item->name, g.params[j], g.args[j].type);
        }
        for (Expr *arg = value->first; arg; arg = arg->next) {
            arg->label = &record_of(value->type)->members[arg->label->index];
        }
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
static Expr *call_value(Checker *c, const Node *n, const Node *callee) {
    Expr *fn = check_as(c, callee, unknown, PLACE);
    fn = closure_receiver(c, callee, fn);
    Type type = fn->type;
    while (reference(type) && reference(*element_of(type))) {
        fn = deref(c, callee, fn);
        type = fn->type;
    }
    if (is_lang(without_reference(type), LI_BOX)) {
        fn = through_boxes(c, fn);
        if (fn->kind == DEREF && fn->type.kind == FUNCTION_TYPE) {
            fn = fn->first;
        }
        type = fn->type;
    }
    Type target = without_reference(type);
    if (!known_for(c, target, LI_NONE, callee)) {
        return make_expr(c, n, CALL_FN, unknown, NULL);
    }
    if (target.kind != FUNCTION_TYPE) {
        if (type.kind != UNKNOWN) {
            check_error(c, required(n, R_CALLEE), "expected a function");
        }
        return make_expr(c, n, CALL_FN, unknown, NULL);
    }
    Function *f = signature_of(target);
    if (!arguments(c, n, f->arity - f->effects.passed)) {
        return failed_call(c, n);
    }
    if (type.kind == MUT_REF && fn->kind != ERASE && fn->kind != TAKE) {
        fn = borrow(c, callee, deref(c, callee, fn), MUT_REF);
        fn->value.reserved = true;
    } else if (type.kind == FUNCTION_TYPE && is_place(fn)) {
        fn = make_expr(c, callee, TAKE, type, fn);
    }
    Expr *e = make_expr(c, n, CALL_FN, f->result, fn);
    e->value.callee = f;
    Expr **tail = &fn->next;
    size_t index = 0;
    for (const Node *a = child(n, R_ARGS); a; a = a->next) {
        *tail = argument(c, a, f->params[index++].type, GIVEN);
        tail = &(*tail)->next;
    }
    (void)pass_effects(c, n, f, (Generics){0}, tail);
    return e;
}
static Expr *call(Checker *c, const Node *n, Type want) {
    const Node *callee = required(n, R_CALLEE);
    while (callee->kind == N_PAREN) {
        callee = required(callee, R_INNER);
    }
    if (callee->kind == N_BRACKET) {
        const Node *base = required(callee, R_BASE);
        if (base->kind == N_NAME && local_binding(c, text(c, base->first))) {
            return call_value(c, n, callee);
        }
        callee = base;
    }
    if (callee->kind == N_FIELD) {
        if (required(n, R_CALLEE)->kind == N_PAREN) {
            return call_value(c, n, callee);
        }
        Expr *result = method_call(c, n, callee, want);
        if (result) {
            return result;
        }
    }
    if ((callee->kind != N_NAME && callee->kind != N_FIELD) ||
        (callee->kind == N_NAME && local_binding(c, text(c, callee->first)))) {
        return call_value(c, n, callee);
    }
    if (callee->kind == N_NAME && equals(spelling(c->syntax, callee->first), "Self")) {
        const Type owner = type_expression(c, callee);
        if (owner.kind == UNKNOWN) {
            return failed_call(c, n);
        }
        const Node *written = required(n, R_CALLEE);
        if (written->kind == N_BRACKET) {
            check_error(c, written, "this takes no generic arguments");
            return failed_call(c, n);
        }
        return construct(c, n, (Constructor){.type = owner, .base = callee}, want);
    }
    if (callee->kind == N_NAME && primitive(text(c, callee->first)).kind != UNKNOWN) {
        check_error(c, callee, "expected a function");
        return failed_call(c, n);
    }
    const Item *item = lookup_item(c->module, callee);
    if (!item || !item->node) {
        return failed_call(c, n);
    }
    if (type_name(item)) {
        Type owner = named_owner(c, item, required(n, R_CALLEE));
        if (owner.kind == STRUCT_TYPE) {
            return construct(c, n, (Constructor){.type = owner, .base = callee}, want);
        }
        if (owner.kind != UNKNOWN) {
            check_error(c, callee, "expected a function");
        }
        return make_expr(c, n, CALL, unknown, NULL);
    }
    if (item->node->kind == N_STRUCT) {
        return construct(
            c, n,
            (Constructor){.type = declared_type(c, item, callee), .base = required(n, R_CALLEE)},
            want);
    }
    if (item->node->kind != N_FN) {
        check_error(c, required(n, R_CALLEE), "expected a function");
        return failed_call(c, n);
    }
    return invoke(c, n, item->value.function, (CallSite){.want = want});
}

Type hint(Checker *c, const Node *n) {
    if (n->kind == N_NAME) {
        const Binding *b = local_binding(c, text(c, n->first));
        if (b) {
            Type type = resolve_type(c->arena, b->type);
            return type.kind == UNKNOWN ? b->type : type;
        }
    }
    if (n->kind == N_NAME || (n->kind == N_FIELD && required(n, R_BASE)->kind == N_NAME &&
                              !local_binding(c, text(c, n->first)))) {
        const Item *item = constant_item(c, n);
        if (item && item->value.constant->state != EVALUATING) {
            compute_item(c, item, n);
            if (item->value.constant->type.name) {
                return item->value.constant->type;
            }
        }
    }
    if (n->kind == N_CHAR) {
        return character;
    }
    if (n->kind == N_PAREN) {
        return hint(c, required(n, R_INNER));
    }
    if (n->kind == N_UNARY) {
        Type value = hint(c, required(n, R_OPERAND));
        switch (tag_of(n, R_OP)) {
        case V_REF:
            return reference_to(c->arena, SHARED_REF, value);
        case V_REF_MUT:
            return reference_to(c->arena, MUT_REF, value);
        case V_DEREF:
            return reference(value) || pointer(value) ? *element_of(value) : unknown;
        default:
            return value;
        }
    }
    if (n->kind == N_BINARY) {
        const Tag op = tag_of(n, R_OP);
        if (op == V_AND || op == V_OR || (op >= V_EQ && op <= V_GE)) {
            return boolean;
        }
        if (op >= V_ASSIGN) {
            return unit;
        }
        const Type left = hint(c, required(n, R_LHS));
        if (numeric(left)) {
            return left;
        }
        const Type right = hint(c, required(n, R_RHS));
        return numeric(right) ? right : unknown;
    }
    if (n->kind == N_ELSE || n->kind == N_CATCH || n->kind == N_TRY) {
        const Node *operand = required(n, R_VALUE);
        Type held = success_type(hint(c, operand));
        if (held.kind == UNKNOWN && operand->kind == N_CALL &&
            required(operand, R_CALLEE)->kind == N_FIELD) {
            const Node *callee = required(operand, R_CALLEE);
            const Node *of = required(callee, R_BASE);
            if (of->kind == N_NAME &&
                equals(spelling(c->syntax, token_of(callee, R_NAME)), "parse")) {
                const Type to = primitive(text(c, of->first));
                if (numeric(to)) {
                    return to;
                }
            }
        }
        return held;
    }
    if (n->kind == N_BRACKET) {
        Type base = receiver_type(hint(c, required(n, R_BASE)));
        if (base.kind == ARRAY_TYPE || base.kind == SLICE_TYPE) {
            const Node *arg = child(n, R_ARGS);
            return arg && arg->kind == N_RANGE ? slice_of(c->arena, *element_of(base))
                                               : *element_of(base);
        }
    }
    if (n->kind == N_BLOCK) {
        const Node *stmt = child(n, R_STATEMENTS);
        if (!stmt) {
            return unit;
        }
        while (stmt->next) {
            stmt = stmt->next;
        }
        return hint(c, stmt);
    }
    if (n->kind == N_INT || n->kind == N_FLOAT) {
        return number(c, n).suffix;
    }
    if (n->kind == N_TRUE || n->kind == N_FALSE) {
        return boolean;
    }
    if (n->kind == N_FIELD) {
        const Type base = receiver_type(hint(c, required(n, R_BASE)));
        const Member *m = member_of(base, text(c, token_of(n, R_NAME)));
        if (m) {
            return m->type;
        }
    }
    if (n->kind == N_CALL && required(n, R_CALLEE)->kind == N_FIELD) {
        const Node *callee = required(n, R_CALLEE);
        const Node *of = required(callee, R_BASE);
        const Type base = hint(c, of);
        const Text name = spelling(c->syntax, token_of(callee, R_NAME));
        if (of->kind == N_NAME && base.kind == UNKNOWN) {
            const Type to = primitive(text(c, of->first));
            if (numeric(to) || to.kind == CHARACTER) {
                if (equals(name, "from") || equals(name, "wrapping_from")) {
                    return to;
                }
                if (equals(name, "fits")) {
                    return boolean;
                }
            }
        }
        if (equals(name, "move")) {
            return base;
        }
        const Type owner = receiver_type(base);
        if ((owner.kind == ARRAY_TYPE || owner.kind == SLICE_TYPE || owner.kind == STR_TYPE) &&
            equals(spelling(c->syntax, token_of(callee, R_NAME)), "len")) {
            return primitive("usize");
        }
        Function *f = method_named(c->checked, owner, text(c, token_of(callee, R_NAME)));
        if (f && owner.kind != UNKNOWN) {
            signature(c->checked, f);
            if (f->result.name && has_receiver(f)) {
                Generics args = fresh_arguments(c->arena, f->generics);
                infer(args, f->owner, owner);
                return substitute(c->arena, args, f->result);
            }
        }
    }
    if (n->kind == N_CALL && required(n, R_CALLEE)->kind == N_NAME) {
        const Item *item = item_named(c->module, text(c, n->first));
        if (item && item->node && item->node->kind == N_STRUCT &&
            !item->value.record->generics.count) {
            return declared_type(c, item, n);
        }
        if (item && item->node && item->node->kind == N_FN && !local_binding(c, item->name)) {
            Function *f = item->value.function;
            if (!f || f->checking) {
                return unknown;
            }
            signature(c->checked, f);
            if (!f->result.name || f->invalid_signature) {
                return unknown;
            }
            Generics args = fresh_arguments(c->arena, f->generics);
            size_t k = 0;
            for (const Node *arg = child(n, R_ARGS); arg && k < f->arity && !inferred(args);
                 arg = arg->next, k++) {
                infer(args, f->params[k].type, hint(c, arg));
            }
            return substitute(c->arena, args, f->result);
        }
    }
    return unknown;
}
static void wrong_operand(Checker *c, const Node *n, Type type) {
    const char *name = unbound_number(type) ? type.name : combine(c->arena, "`", type.name, "`");
    check_error(c, n, combine(c->arena, "this operator does not take ", name, ""));
}
static Expr *infer_expression(Checker *c, const Node *n, Type want, Expect expect);
static Expr *binary_expr(Checker *c, const Node *n, Type want) {
    const Tag op = tag_of(n, R_OP);
    const Node *left = required(n, R_LHS), *right = required(n, R_RHS);
    const bool compare = op >= V_EQ && op <= V_GE;
    const bool logic = op == V_AND || op == V_OR;
    const bool assign = op >= V_ASSIGN;
    const bool value_result = !assign && !compare && !logic && want.kind != UNIT && !want.variable;
    Type expected = unknown;
    if (logic) {
        expected = boolean;
    } else if (value_result &&
               (numeric(want) || (left->kind == N_BINARY && want.kind != UNKNOWN))) {
        expected = want;
    } else if (!assign && (compare || want.kind == UNKNOWN || want.kind == UNIT || want.variable) &&
               hint(c, left).kind == UNKNOWN) {
        const Type other = hint(c, right);
        if (numeric(other)) {
            expected = other;
        }
    }
    Expr *lhs = infer_expression(c, left, expected, PLACE);
    if (!logic && op != V_ASSIGN && !builtin_operand(lhs->type)) {
        return binary_trait(c, n, lhs);
    }
    if (!compare && !logic && op != V_ASSIGN && numeric(lhs->type) &&
        mixed_operator(c, op, lhs->type, hint(c, right))) {
        return binary_trait(c, n, lhs);
    }
    if (value_result) {
        expected = want;
    }
    if (!require_type(c, left, expected, lhs->type)) {
        lhs->type = unknown;
    }
    const Expect rhs_usage = lhs->type.kind == UNKNOWN ? INVALID_HINT
                             : op == V_ASSIGN          ? GIVEN
                                                       : PLACE;
    const bool diverges = !assign && lhs->type.kind == NEVER;
    const Type beside = logic ? boolean : diverges ? expected : lhs->type;
    Expr *rhs = check_as(c, right, beside, rhs_usage);
    if (op == V_ASSIGN && rhs_usage == INVALID_HINT) {
        rhs = given(c, rhs, beside, GIVEN);
    }
    lhs->next = rhs;
    if (assign) {
        changeable(c, lhs, ASSIGN_VALUE);
        if ((lhs->kind == DEREF || lhs->kind == SLICE) && unsized(lhs->type)) {
            check_error(
                c, left,
                combine(
                    c->arena, "a `", lhs->type.name,
                    "` behind a reference is not replaced: how much it takes there is not known"));
        }
    }
    const Tag operation = op > V_ASSIGN ? assignment_op(op) : op;
    const bool arithmetic =
        operation == V_ADD || operation == V_SUB || operation == V_MUL || operation == V_DIV;
    Type type = diverges ? rhs->type : lhs->type;
    if (!logic && op != V_ASSIGN && type.kind != UNKNOWN && type.kind != NEVER && !integer(type) &&
        type.kind != UNBOUND_INT && !(compare && type.kind == CHARACTER) &&
        !((compare || arithmetic) && (type.kind == FLOAT || type.kind == UNBOUND_FLOAT)) &&
        !((op == V_EQ || op == V_NE) && type.kind == BOOLEAN)) {
        wrong_operand(c, left, type);
        type = unknown;
    }
    Type result = type;
    if (assign) {
        result = unit;
    } else if (compare || logic) {
        result = boolean;
    }
    Expr *expr = make_expr(c, n, BINARY, result, lhs);
    expr->value.op = op;
    return expr;
}
static Expr *check_block(Checker *c, const Node *n, Type want, Expect expect) {
    const Turn *saved_turn = c->turn;
    Binding *outer = c->bindings;
    Expr *block = make_expr(c, n, BLOCK, unit, NULL);
    Expr **tail = &block->first;
    bool has_value = false;
    const Node *statements = child(n, R_STATEMENTS);
    BlockNames names = {0};
    start_names(c, &names, statements);
    for (const Node *stmt = statements; stmt; stmt = stmt->next) {
        const bool value = !stmt->next && stmt->kind != N_LET && stmt->kind != N_COMPTIME_LET &&
                           stmt->kind != N_DEFER;
        has_value = value;
        const Expect usage = value ? expect : DISCARD;
        if (value && usage == RETURNED && want.kind == UNKNOWN && c->function->enclosing) {
            want = c->function->result;
        }
        const Function *owner = c->function->enclosing ? c->function->enclosing : c->function;
        const Variable *mark = owner->variables;
        Expr *e = check_tail(c, stmt, value ? want : unit, usage);
        if (!value && owner->variables != mark) {
            settle_numbers(c, mark);
        }
        *tail = e;
        tail = &e->next;
        if (value) {
            block->type = e->kind == UNPACK ? unit : e->type;
        }
        index_names(c, &names);
    }
    end_names(c, &names);
    c->bindings = outer;
    c->turn = saved_turn;
    if (block->type.kind == UNIT && want.kind != UNIT && !has_value) {
        if (expect == RETURNED && same_type(want, c->function->result) &&
            success_type(want).kind == UNIT) {
            return returned(c, block, want);
        } else {
            require_type(c, n, want, unit);
        }
    }
    return block;
}
static Binding *new_binding(Checker *c, const Token *at, Type type) {
    Binding *b = NEW(c->arena, Binding, 1);
    *b = (Binding){
        .function = c->function, .name = text(c, at), .at = at, .type = type, .outer = c->bindings};
    remember_binding(c, b);
    c->bindings = b;
    return b;
}
Binding *bind_name(Checker *c, const Token *at, Type type) {
    Binding *b = new_binding(c, at, type);
    check_binding_name(c->syntax, b);
    return b;
}
Binding *bind_local(Checker *c, const Node *pat, Type type) {
    const Token *at = pat->kind == N_MUT_BIND ? token_of(pat, R_NAME) : pat->first;
    Binding *b = new_binding(c, at, type);
    b->mutable = pat->kind == N_MUT_BIND;
    b->usage = UNREAD_NAME;
    return b;
}
static bool variant_pattern(Checker *c, const Node *pat) {
    while (pat->kind == N_BINARY && tag_of(pat, R_OP) == V_BIT_OR) {
        pat = required(pat, R_LHS);
    }
    if (pat->kind == N_CALL) {
        pat = required(pat, R_CALLEE);
    }
    if (pat->kind == N_FIELD) {
        const Node *base = required(pat, R_BASE);
        const Item *item =
            base->kind == N_NAME ? item_named(c->module, text(c, base->first)) : NULL;
        return !item || !item->node || item->node->kind != N_FILE;
    }
    return pat->kind == N_VARIANT_NAME ||
           (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE);
}
static bool unpack(Checker *c, const Node *pat) {
    return (pat->kind != N_NAME && pat->kind != N_MUT_BIND) ||
           (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE);
}
Expr *let_pattern(Checker *c, const Node *n, const Node *pat, Expr *value, Type type) {
    if (unpack(c, pat)) {
        const size_t before = c->syntax->error_count;
        if (destructures(c, pat)) {
            value = pattern_subject(c, value);
        }
        Expr *shape = check_pattern(c, pat, value, c->bindings);
        shape->next = value;
        Expr *stmt = make_expr(c, n, UNPACK, type, shape);
        if (shape->type.kind != UNKNOWN && before == c->syntax->error_count) {
            record_match(c, stmt);
        }
        return stmt;
    }
    Binding *b = n->kind == N_FOR ? pattern_binding(c, pat, type) : bind_local(c, pat, type);
    check_binding_name(c->syntax, b);
    Expr *e = make_expr(c, n, LET, unit, value);
    e->value.binding = b;
    return e;
}
static Expr *check_inner(Checker *c, const Node *n, Type want, Expect expect) {
    if (c->function->node && c->function->node->kind == N_ATTRIBUTE &&
        n == required(c->function->node, R_VALUE)) {
        const Node *written = n->kind == N_CALL ? required(n, R_CALLEE) : n;
        const Node *head = written->kind == N_BRACKET ? required(written, R_BASE) : written;
        if (head->kind == N_NAME && primitive(text(c, head->first)).kind != UNKNOWN) {
            check_error(c, head, "expected a type");
            return make_expr(c, n, STRUCT, unknown, NULL);
        }
        if (head->kind == N_NAME || head->kind == N_FIELD) {
            const Item *item = path_item(c->module, head);
            if (item && item->node && item->node->kind == N_STRUCT) {
                const Type owner = declared_type(c, item, written);
                return construct(c, n, (Constructor){.type = owner, .base = written}, want);
            }
            if (item && item->node && !type_name(item)) {
                check_error(c, written, "expected a type");
                return make_expr(c, n, STRUCT, unknown, NULL);
            }
        }
    }
    if (n->kind == N_FIELD) {
        Expr *property = reflected_value(c, n);
        if (property) {
            return property;
        }
    }
    if (n->kind == N_CALL || n->kind == N_FIELD || n->kind == N_VARIANT_NAME || n->kind == N_NAME) {
        const Node *head = n->kind == N_CALL ? required(n, R_CALLEE) : n;
        if (head->kind == N_VARIANT_NAME) {
            check_error(c, head,
                        combine(c->arena, "`.", text(c, token_of(head, R_NAME)),
                                "` leaves out the enum, as a pattern alone may: a value is written "
                                "with it, as `Shape.Circle`"));
            return make_expr(c, n, VARIANT, unknown, NULL);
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
            if (expect == RETURNED && ctor.variant && ctor.variant->count == 1 &&
                n->kind == N_CALL) {
                const Type inside = success_type(want);
                const Node *arg = child(n, R_ARGS);
                if (arg && !same_type(inside, want) && record_if_any(inside) &&
                    named_record(inside)->item == named_record(ctor.type)->item) {
                    const Type supplied = hint(c, arg);
                    if (arg->kind == N_INT || arg->kind == N_FLOAT ||
                        (supplied.kind != UNKNOWN && !same_type(supplied, inside))) {
                        want = inside;
                    }
                }
            }
            return construct(c, n, ctor, want);
        }
    }
    switch (n->kind) {
    case N_BLOCK:
        return check_block(c, n, want, expect);
    case N_UNSAFE: {
        check_unsafe(c->module, n->first->span);
        const bool previous = c->in_unsafe;
        c->in_unsafe = true;
        Expr *body = check_block(c, required(n, R_BODY), want, expect);
        c->in_unsafe = previous;
        return body;
    }
    case N_WITH:
        return with_effect(c, n, want, expect);
    case N_COMPTIME:
        return comptime_expr(c, n, want, expect);
    case N_COMPTIME_LET:
        return local_constant(c, n);
    case N_LET: {
        const Node *pat = required(n, R_PATTERN);
        const Node *annotation = child(n, R_TY);
        const Type ty = type_expression(c, annotation);
        const Expect usage = annotation && ty.kind == UNKNOWN ? INVALID_HINT
                             : unpack(c, pat)                 ? PLACE
                                                              : GIVEN;
        const Node *init = required(n, R_VALUE);
        if (init->kind == N_ELSE && variant_pattern(c, pat)) {
            const Node *taken = required(init, R_VALUE);
            const Token *at = taken->last + 1;
            while (at < init->last && at->kind != T_ELSE) {
                ++at;
            }
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = "this `else` is for the `None` of an `Option`, as `(x else "
                                       "y)`, and not for what the pattern does not match, which an "
                                       "`if … is` or a `match` tests for"});
            (void)check_as(c, taken, unknown, PLACE);
            (void)check_as(c, required(init, R_OTHERWISE), unknown, INVALID_HINT);
            return let_pattern(c, n, pat, make_expr(c, init, LITERAL, unknown, NULL), unknown);
        }
        Expr *value = check_as(c, init, ty, usage);
        const Type type = annotation ? ty : value->type;
        return let_pattern(c, n, pat, value, type);
    }
    case N_ARRAY:
        return array_literal(c, n, want, expect);
    case N_BRACKET: {
        const Node *base = required(n, R_BASE);
        const Item *item = path_item(c->module, base);
        const char *name = text(c, base->first);
        if ((base->kind == N_NAME || item) && !local_binding(c, name)) {
            if (!item && (implicit_variant(spelling(c->syntax, base->first)) != LI_NONE ||
                          turn_named(c, base))) {
                return index_expr(c, n, want);
            }
            if (item && item->node->kind == N_COMPTIME_LET && !type_name(item)) {
                return index_expr(c, n, want);
            }
            if (!item && !strcmp(name, "Self")) {
                if (type_expression(c, base).kind == UNKNOWN) {
                    return make_expr(c, n, LITERAL, unknown, NULL);
                }
            } else if (!item && primitive(name).kind == UNKNOWN && strcmp(name, "Array") != 0) {
                item = lookup_item(c->module, base);
                if (!item || !item->node) {
                    return make_expr(c, n, LITERAL, unknown, NULL);
                }
            }
            check_error(
                c, n,
                item && item->node->kind == N_FN
                    ? "a function is given as a `fn` by its name alone, which says its arguments, "
                      "or by a closure that calls it"
                    : "expected a value");
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
        return index_expr(c, n, want);
    }
    case N_TUPLE: {
        Expr *value = make_expr(c, n, TUPLE, unknown, NULL);
        value->type = tuple(c, n, value, want);
        return value;
    }
    case N_FIELD: {
        if (required(n, R_BASE)->kind == N_NAME && !local_binding(c, text(c, n->first))) {
            const Item *module = item_named(c->module, text(c, n->first));
            if (module && module->node && module->node->kind == N_FILE) {
                const Item *member = lookup_item(c->module, n);
                if (member && member->node && member->node->kind == N_COMPTIME_LET &&
                    !type_name(member)) {
                    return computed(c, member->value.constant, n);
                }
                if (member && member->node && member->node->kind == N_FN) {
                    return check_closure(c, n, want, member->value.function);
                }
                if (member) {
                    check_error(c, n, "expected a value");
                }
                return make_expr(c, n, LITERAL, unknown, NULL);
            }
        }
        if (equals(spelling(c->syntax, n->last), "move")) {
            const char *path = copy_text(c->arena, span_text(c->syntax, span_of(n)));
            check_error(c, n, combine(c->arena, "`move` is called: `", path, "()`"));
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
        Expr *constant = associated_value(c, n);
        if (constant) {
            return constant;
        }
        const Node *of = required(n, R_BASE);
        if (of->kind == N_BRACKET) {
            const Node *head = required(of, R_BASE);
            const Item *item = path_item(c->module, head);
            if (item && item->node->kind == N_FN && !local_binding(c, text(c, head->first))) {
                of = head;
            }
        }
        Expr *base = check_as(c, of, unknown, PLACE);
        const Node *written = base->node;
        base = auto_deref(c, base);
        if (!known_for(c, base->type, LI_NONE, written)) {
            return make_expr(c, n, PROJECT, unknown, base);
        }
        if (is_lang(base->type, LI_BOX) && named_record(base->type)->item->module != c->module) {
            base = through_boxes(c, base);
        }
        if (!known_fields(c, n, base->type)) {
            return make_expr(c, n, PROJECT, unknown, base);
        }
        const Member *field = find_member(c, base->type, token_of(n, R_NAME));
        Expr *e = make_expr(c, n, PROJECT, field ? field->type : unknown, base);
        e->value.member = field;
        return e;
    }
    case N_NAME: {
        const char *name = text(c, n->first);
        if ((!strcmp(name, "test") || !strcmp(name, "bench")) && c->function->constant &&
            condition_operand(c->function->node, n)) {
            return make_expr(c, n, LITERAL, boolean, NULL);
        }
        Binding *b = local_binding(c, name);
        const Parameter *param = parameter_named(c->generics, name);
        if (!b && param && param->node->kind == N_VALUE_PARAM) {
            Argument arg = c->generics.args[param->index];
            Expr *value = make_expr(c, n, PARAM_VALUE, param->value_type, NULL);
            if (arg.symbol) {
                value->value.parameter = arg.symbol;
            } else {
                value->kind = LITERAL;
                value->value.bits = arg.bits;
            }
            return value;
        }
        if (!b) {
            if (!strcmp(name, "Self")) {
                const Type owner = type_expression(c, n);
                if (owner.kind != UNKNOWN) {
                    check_error(c, n, "expected a value");
                }
                return make_expr(c, n, LITERAL, unknown, NULL);
            }
            const Item *resolved = item_named(c->module, name);
            if (!resolved && !param && implicit_type(name) != LI_NONE) {
                resolved = lookup_item(c->module, n);
                if (!resolved) {
                    return make_expr(c, n, LITERAL, unknown, NULL);
                }
            }
            if (!param && resolved) {
                if (!resolved->node) {
                    return make_expr(c, n, LITERAL, unknown, NULL);
                }
                check_available(c->module, n->first, resolved->module, resolved->node);
                if (resolved->node->kind == N_FN) {
                    return check_closure(c, n, want, resolved->value.function);
                }
                if (resolved->node->kind == N_EFFECT) {
                    return effect_value(c, n, resolved->value.trait);
                }
            }
            const Item *constant = constant_item(c, n);
            if (!param && constant) {
                return computed(c, constant->value.constant, n);
            }
            if (type_name(resolved) && named_type(c, resolved, n).kind == UNKNOWN) {
                return make_expr(c, n, LITERAL, unknown, NULL);
            }
            if (param || resolved || turn_named(c, n) || !strcmp(name, "Array") ||
                primitive(name).kind != UNKNOWN) {
                check_error(c, n, "expected a value");
            } else {
                named(c, n->first, "` is not declared");
            }
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
        if (b->constant) {
            return computed(c, b->constant, n);
        }
        if (c->function->constant && b->function != c->function) {
            check_error(c, n,
                        combine(c->arena, "`", b->name,
                                "` is no comptime value: it is known only as the program runs"));
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
        if (b->payload) {
            const char *start =
                combine(c->arena, "`", b->name,
                        "` is no value: it stands for all that a variant holds, read by `");
            const char *other = combine(c->arena, start, b->name, ".get(f)` and `");
            check_error(c, n, combine(c->arena, other, b->name, ".field(name)`"));
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
        Expr *e = make_expr(c, n, BINDING, b->type, NULL);
        e->value.binding = b;
        return e;
    }
    case N_PAREN:
        return check_inner(c, required(n, R_INNER), want, expect);
    case N_UNIT:
        return make_expr(c, n, LITERAL, unit, NULL);
    case N_INT:
    case N_FLOAT:
        return literal(c, n, want, expect, POSITIVE);
    case N_CLOSURE:
        return check_closure(c, n, want, NULL);
    case N_STR:
        return check_string(c, n, want);
    case N_CHAR: {
        Expr *e = make_expr(c, n, LITERAL, character, NULL);
        e->value.bits = n->first->character;
        return e;
    }
    case N_TRUE:
    case N_FALSE: {
        Expr *e = make_expr(c, n, LITERAL, boolean, NULL);
        e->value.bits = n->kind == N_TRUE;
        return e;
    }
    case N_CALL:
        return call(c, n, want);
    case N_UNARY: {
        const Tag op = tag_of(n, R_OP);
        const Node *operand = required(n, R_OPERAND);
        if (op == V_NEG && (operand->kind == N_INT || operand->kind == N_FLOAT)) {
            return literal(c, n, want, expect, NEGATIVE);
        }
        if (op == V_REF || op == V_REF_MUT) {
            Type hint_type = reference(want) || pointer(want) ? *element_of(want) : unknown;
            if (hint_type.kind == FUNCTION_TYPE) {
                hint_type = unknown;
            }
            const Expect usage = expect == INVALID_HINT ? INVALID_HINT : PLACE;
            Expr *place = check_as(c, operand, hint_type, usage);
            if (hint_type.kind != UNKNOWN && place->type.kind != NEVER &&
                !equate(hint_type, place->type) && !can_unsize(hint_type, place->type)) {
                return make_expr(c, n, BORROW, unknown, place);
            }
            if (place->type.kind == FUNCTION_TYPE && !behind_reference(place)) {
                check_error(c, n,
                            "a `fn` held by value is called once, and is not lent: a `&fn` is "
                            "called any number of times");
                return make_expr(c, n, BORROW, unknown, place);
            }
            return borrow(c, n, place, op == V_REF ? SHARED_REF : MUT_REF);
        }
        if (op == V_DEREF_MUT) {
            check_error(c, n,
                        "`*mut` writes a type: `&mut x` is taken where a `*mut T` is, and `*x` "
                        "reads what `x` refers to");
            Expr *none = make_expr(c, operand, LITERAL, unknown, NULL);
            return make_expr(c, n, DEREF, unknown, none);
        }
        if (op == V_DEREF) {
            Expr *arg = check_as(c, operand, unknown, PLACE);
            if (!known_for(c, arg->type, LI_NONE, operand)) {
                return make_expr(c, n, DEREF, unknown, arg);
            }
            return deref(c, n, arg);
        }
        if (op != V_NEG && op != V_NOT) {
            break;
        }
        const Type operand_hint =
            numeric(want) && builtin_operand(hint(c, operand)) ? want : unknown;
        Expr *arg = check_as(c, operand, operand_hint, PLACE);
        if (!builtin_operand(arg->type)) {
            return unary_trait(c, n, arg);
        }
        const Type type = arg->type;
        if (type.kind != UNKNOWN && type.kind != NEVER &&
            (op == V_NEG ? type.kind != SIGNED && type.kind != FLOAT && !unbound_number(type)
                         : !integer(type) && type.kind != UNBOUND_INT && type.kind != BOOLEAN)) {
            wrong_operand(c, arg->node, type);
            arg->type = unknown;
        }
        Expr *e = make_expr(c, n, UNARY, arg->type, arg);
        e->value.op = op;
        return e;
    }
    case N_MATCH:
        return match_expr(c, n, want, expect);
    case N_IS:
        return check_condition(c, n, false);
    case N_BINARY:
        if (tag_of(n, R_OP) == V_AND) {
            return check_condition(c, n, false);
        }
        return binary_expr(c, n, want);
    case N_IF: {
        Binding *outer = c->bindings;
        Expr *cond = check_condition(c, required(n, R_CONDITION), true);
        const Node *other = child(n, R_OTHERWISE);
        Type branch_type = other ? want : unit;
        if (other && branch_type.kind == UNKNOWN && hint(c, required(n, R_THEN)).kind == UNKNOWN) {
            const Type other_type = hint(c, other);
            if (numeric(other_type)) {
                branch_type = other_type;
            }
        }
        const Expect usage = other ? expect : DISCARD;
        Expr *then = check_as(c, required(n, R_THEN), branch_type, usage);
        c->bindings = outer;
        cond->next = then;
        Type result = unit;
        if (other) {
            const Type expected =
                want.kind != UNKNOWN || then->type.kind == NEVER ? want : then->type;
            Expr *alt = check_as(c, other, expected, expect);
            then->next = alt;
            result = then->type.kind == NEVER ? alt->type : then->type;
        }
        return make_expr(c, n, IF, result, cond);
    }
    case N_FOR:
        return for_loop(c, n);
    case N_REST:
        rest_outside_pattern(c, n);
        return make_expr(c, n, LITERAL, unknown, NULL);
    case N_RANGE:
        return range_value(c, n, want);
    case N_WHILE:
    case N_LOOP: {
        Binding *before = c->bindings;
        Expr *cond = n->kind == N_WHILE ? check_condition(c, required(n, R_CONDITION), true) : NULL;
        Loop *outer = c->loop;
        Loop loop = {0};
        c->loop = &loop;
        Expr *body = check_as(c, required(n, R_BODY), unit, DISCARD);
        c->loop = outer;
        c->bindings = before;
        if (cond) {
            cond->next = body;
        }
        Expr *first = cond ? cond : body;
        return make_expr(c, n, cond ? WHILE : LOOP, cond || loop.breaks ? unit : never, first);
    }
    case N_BREAK:
    case N_CONTINUE:
        if (!c->loop && c->turn) {
            named(
                c, n->first,
                "` does not leave a `comptime for`, which is unrolled as the program is compiled");
            return make_expr(c, n, BREAK, never, NULL);
        }
        if (!c->loop && c->deferred) {
            named(c, n->first, "` cannot leave a deferred call");
            return make_expr(c, n, BREAK, never, NULL);
        }
        if (!c->loop) {
            check_error(c, n,
                        n->kind == N_BREAK ? "`break` is outside a loop"
                                           : "`continue` is outside a loop");
            return make_expr(c, n, BREAK, never, NULL);
        }
        if (n->kind == N_BREAK) {
            c->loop->breaks = true;
        }
        return make_expr(c, n, n->kind == N_BREAK ? BREAK : CONTINUE, never, NULL);
    case N_TRY:
    case N_ELSE:
    case N_CATCH:
        return split_fallible(c, n);
    case N_FAIL:
        return fail_expr(c, n);
    case N_RETURN: {
        if (c->deferred) {
            diagnose(c->syntax, (Problem){.span = n->first->span,
                                          .text = "`return` cannot leave a deferred call"});
        }
        const Node *v = child(n, R_VALUE);
        if (standalone_constant(c->function)) {
            diagnose(c->syntax,
                     (Problem){.span = n->first->span, .text = "`return` is outside a function"});
            if (v) {
                (void)check_as(c, v, unknown, INVALID_HINT);
            }
            return make_expr(c, n, RETURN, never, NULL);
        }
        const Type result = c->function->result;
        Expr *value = NULL;
        if (v) {
            const Expect usage =
                result.kind == UNKNOWN && !c->function->enclosing ? INVALID_HINT : RETURNED;
            value = check_as(c, v, result, usage);
        } else if (result.kind != UNIT && success_type(result).kind == UNIT) {
            check_error(c, n,
                        combine(c->arena, "expected `", result.name,
                                "`, found `()`: `return ()` gives one"));
        } else {
            require_type(c, n, result, unit);
        }
        if (c->function->enclosing && c->function->result.kind == UNKNOWN) {
            c->function->result = value ? value->type : unit;
        }
        return make_expr(c, n, RETURN, never, value);
    }
    case N_DEFER: {
        const Node *call_node = required(n, R_VALUE);
        if (call_node->kind == N_TRY && required(call_node, R_VALUE)->kind == N_CALL) {
            diagnose(c->syntax,
                     (Problem){.span = call_node->last->span,
                               .text = "`?` cannot leave a deferred call, which runs as its block "
                                       "ends: a call whose error is returned is made before"});
            (void)check_expr(c, required(call_node, R_VALUE), unknown);
            return make_expr(c, n, DEFER, unit, NULL);
        }
        const bool call = call_node->kind == N_CALL;
        if (!call) {
            check_error(c, call_node, "`defer` takes a call");
        }
        Loop *outer = c->loop;
        const bool deferred = c->deferred;
        c->loop = NULL;
        c->deferred = true;
        const Expect usage = call ? DISCARD : INVALID_HINT;
        Expr *value = check_as(c, call_node, call ? unit : unknown, usage);
        c->deferred = deferred;
        c->loop = outer;
        return make_expr(c, n, DEFER, unit, value);
    }
    default:
        break;
    }
    check_error(c, n, "expected a value");
    return make_expr(c, n, LITERAL, unknown, NULL);
}

static Expr *infer_expression(Checker *c, const Node *n, Type want, Expect expect) {
    Type inner = want.kind == INFER_TYPE ? unknown : want;
    if (expect == RETURNED && same_type(want, resolve_type(c->arena, c->function->result)) &&
        (n->kind == N_INT || n->kind == N_FLOAT || n->kind == N_UNARY || n->kind == N_BINARY ||
         n->kind == N_ARRAY || n->kind == N_TUPLE)) {
        inner = success_type(want);
        if (inner.kind == INFER_TYPE) {
            inner = unknown;
        }
    }
    const bool previous = c->invalid_hint;
    if (expect == INVALID_HINT) {
        c->invalid_hint = true;
    } else if (want.kind != UNKNOWN || expect == PLACE) {
        c->invalid_hint = false;
    }
    Expr *e = check_inner(c, n, inner, expect);
    e->type = resolve_type(c->arena, e->type);
    c->invalid_hint = previous;
    if (expect == INVALID_HINT) {
        // There is no parameter or field layout to lower this value into.
        c->function->invalid = true;
        abandon_inference(e->type);
    }
    if (e->type.nested >= TYPE_LIMIT) {
        check_error(c, n, "the type of this is written with more than 65536 types");
        e->type = unknown;
    }
    if (incomplete_layout(e->type)) {
        c->function->invalid = true;
    }
    return e;
}
void check_discard(Checker *c, const Node *at, Type type) {
    if (type.kind != UNIT && type.kind != UNKNOWN && type.kind != NEVER && !unbound_number(type)) {
        check_error(c, at, "this value is not used: `.drop()` discards it");
    }
}
// Whether what it gives is what a block or an arm in it gives, which was checked as it was read.
static bool gives_inner(const Expr *e) {
    return (e->kind == CHOSEN && e->type.kind != UNIT) ||
           (e->kind == MATCH && e->node->kind == N_MATCH) || e->kind == UNPACK ||
           (e->kind == BLOCK && e->node->kind == N_BLOCK) ||
           (e->kind == IF && e->first->next->next);
}
Expr *check_tail(Checker *c, const Node *n, Type want, Expect expect) {
    Expr *e = check_as(c, n, want, expect);
    return expect == PLACE && !gives_inner(e) ? given(c, e, unknown, GIVEN) : e;
}
Expr *check_as(Checker *c, const Node *n, Type want, Expect expect) {
    want = resolve_type(c->arena, want);
    Expr *e = infer_expression(c, n, want, expect);
    if (gives_inner(e)) {
        if (want.kind == INFER_TYPE) {
            require_type(c, n, want, e->type);
        }
        return e;
    }
    const Node *at = e->kind == TAKE ? e->node : n;
    if ((expect == DISCARD || (expect == RETURNED && want.kind == UNIT)) && must_close(e->type)) {
        check_error(c, at, "this value is must-close, and is neither closed nor passed on here");
        return e;
    }
    if (expect == DISCARD) {
        if (unresolved_projection(e->type)) {
            delay_use(c, DISCARD_VALUE, e, unit);
        } else {
            check_discard(c, at, e->type);
        }
        return e;
    }
    if (expect != PLACE && expect != INVALID_HINT) {
        e = given(c, e, want, expect);
    }
    if (expect == RETURNED) {
        if (unresolved_projection(e->type) && !same_type(want, e->type)) {
            delay_use(c, WRAP_RESULT, e, want);
            return e;
        }
        e = returned(c, e, want);
    }
    if (expect == PLACE && can_unsize(want, e->type)) {
        return e;
    }
    if (pointer(want) && want.kind != e->type.kind && (reference(e->type) || pointer(e->type)) &&
        (want.kind == RAW_PTR || e->type.kind == MUT_REF) &&
        equate(*element_of(want), *element_of(e->type))) {
        return make_expr(c, n, TO_POINTER, resolve_type(c->arena, want), e);
    }
    if (reference(want) && want.kind == e->type.kind) {
        assert(element_if_any(want));
        assert(element_if_any(e->type));
        if (element_of(want)->kind == DYN_TYPE &&
            !is_effect(object_bound(*element_of(want))->trait) &&
            !same_type(*element_of(want), *element_of(e->type)) && !unsized(*element_of(e->type))) {
            return erase_reference(c, at, want, e);
        }
        if (element_of(want)->kind == SLICE_TYPE &&
            can_unsize(*element_of(want), *element_of(e->type))) {
            return make_expr(c, n, UNSIZE, want, e);
        }
    }
    // A closure that is given away is no reference to one.
    if (e->kind != TAKE || !reference(want)) {
        e = coerce_closure(c, n, e, want);
    }
    e = fit_dynamic(c, at, want, e);
    if (!require_type(c, at, want, e->type)) {
        e->type = unknown;
    }
    return e;
}

const char *qualified_module(Arena *arena, const Checked *checked, const Module *module) {
    const Package *package = module->scope->package;
    char *path = copy_text(arena, (Text){module->name, strlen(module->name)});
    for (char *s = path; *s; s++) {
        if (*s == '/') {
            *s = '.';
        }
    }
    return !package->manifest.name || (checked->built == 1 && package->built)
               ? path
               : combine(arena, package->manifest.name, "/", path);
}
const char *qualified_name(Arena *arena, const Checked *checked, const Module *module,
                           const char *identifier) {
    return combine(arena, qualified_module(arena, checked, module), ".", identifier);
}
static void declare(Checker *c, Function *f) {
    const Node *n = f->node;
    const Token *at = token_of(n, R_NAME);
    f->qualified = qualified_name(c->arena, c->checked, f->module, f->name);
    const bool main_function = !strcmp(f->name, "main") && !strcmp(f->module->name, "main");
    const bool test = n->kind == N_TEST;
    const bool external = !test && tag_of(n, R_LINKAGE) == V_EXTERN;
    const bool unsafe_fn = !test && tag_of(n, R_SAFETY) == V_UNSAFE;
    if (external && !unsafe_fn) {
        const Token *keyword = n->first;
        while (keyword < at && keyword->kind != T_EXTERN) {
            ++keyword;
        }
        diagnose(c->syntax, (Problem){.span = keyword->span,
                                      .text = "an external function is written `unsafe extern fn`, "
                                              "and one that C calls has a body"});
    }
    bool intrinsic = false;
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        if (!test && !intrinsic && mark_named(c->syntax, a, "intrinsic")) {
            intrinsic = true;
        } else if (!lang_marker(c->syntax, a) && !speed_hint(c->syntax, a) &&
                   !deprecated_marker(c->syntax, a) && !program_marker(c->syntax, a)) {
            unknown_marker(c->syntax, a);
            f->unread_signature = true;
            intrinsic = false;
            break;
        }
    }
    if (main_function && child(n, R_GENERICS)) {
        named(c, at, "` takes no generic parameters");
        return;
    }
    if (!test && token_of(n, R_VARIADIC) && !external) {
        diagnose(
            c->syntax,
            (Problem){.span = token_of(n, R_VARIADIC)->span,
                      .text = "only a function of a library takes more arguments, past `...`"});
    }
    f->missing_body = !external && !intrinsic && !f->trait && !child(n, R_BODY);
    if (f->unread_signature) {
        return;
    }
    function_bounds(c, f);
    f->result = child(n, R_RET) ? read_type(c, child(n, R_RET)) : unit;
    const Node *params = child(n, R_PARAMS);
    f->arity = node_count(params);
    f->params = NEW(c->arena, Binding, f->arity + node_count(child(n, R_USES)));
    for (size_t i = 0; i < f->arity; i++, params = params->next) {
        const Token *token = token_of(params, R_NAME);
        Binding *b = &f->params[i];
        *b = (Binding){.name = text(c, token),
                       .at = token,
                       .function = f,
                       .type = read_type(c, required(params, R_TY)),
                       .mutable = tag_of(params, R_MUTABILITY) == V_MUTABLE,
                       .outer = i ? &f->params[i - 1] : NULL,
                       .previous = i ? &f->params[i - 1] : NULL,
                       .slot = i + 1};
        check_receiver(c, f, params, i);
        if (external) {
            external_type(c, required(params, R_TY), b->type);
        }
        if (f->unread_signature) {
            continue;
        }
        for (Binding *other = b->outer; other; other = other->outer) {
            if (!strcmp(b->name, other->name)) {
                redeclared(c->syntax, token, b->name, other->at);
                break;
            }
        }
    }
    if (operation(f)) {
        read_effects(c, f);
    }
    c->exposure = V_PRIVATE;
    if (intrinsic && f->unread_signature) {
        f->missing_body = !external && !f->trait && !child(n, R_BODY);
    } else if (intrinsic) {
        check_intrinsic(f, c->checked->program->core);
        if (f->intrinsic == TARGET_OS || f->intrinsic == TARGET_ARCH) {
            const Target target = c->checked->program->target;
            const char *name =
                f->intrinsic == TARGET_OS ? os_variant(target.os) : arch_variant(target.arch);
            const Variant *variant = variant_named(record_if_any(f->result), name);
            if (!variant || variant->count) {
                diagnose(c->syntax,
                         (Problem){.span = at->span,
                                   .text = combine(c->arena, "the target needs the variant `", name,
                                                   "` without fields")});
                f->intrinsic = NO_INTRINSIC;
            }
        }
    }
    if (unsafe_fn) {
        check_unsafe(f->module, at->span);
    }
    if (external) {
        if (f->result.kind != UNIT && f->result.kind != NEVER) {
            external_type(c, child(n, R_RET), f->result);
        }
    }
    if (test || (main_function && !external)) {
        check_entry(c, f, at);
    }
    const size_t written = f->arity;
    effect_parameters(c, f);
    if (!external && !f->unread_signature && !result_sources(c, f)) {
        f->unread_signature = true;
        f->result = unknown;
    }
    if (!f->unread_signature) {
        for (size_t i = 0; i < written; ++i) {
            check_binding_name(c->syntax, &f->params[i]);
        }
    }
}

bool check(Checked *checked) {
    Program *program = checked->program;
    if (!check_packages(program)) {
        return false;
    }
    Checker state = {.checked = checked, .arena = program->arena};
    Checker *c = &state;
    for (Package *p = program->packages; p; p = p->next) {
        if (p->built) {
            ++checked->built;
        }
    }
    checked->tail = &checked->functions;
    checked->block_tail = &checked->blocks;
    checked->default_tail = &checked->defaults;
    checked->body_tail = &checked->bodies;
    checked->constants.arena = c->arena;
    resolve(checked);
    read_conditions(checked);
    size_t records = 0;
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->syntax = &m->syntax;
            c->module = m;
            for (Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
                    Record *r = item->value.record;
                    ++records;
                    r->generics = parameters(c, (Generics){0}, item->node);
                    r->name = instance_name(c->arena, item->name, r->generics);
                } else if (item->node->kind == N_TRAIT || item->node->kind == N_EFFECT) {
                    define_trait(c, item);
                }
            }
        }
    }
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->syntax = &m->syntax;
            c->module = m;
            for (Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind == N_TRAIT) {
                    supertraits(c, item->value.trait);
                }
            }
        }
    }
    settle_supertraits(c);
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->syntax = &m->syntax;
            c->module = m;
            for (Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
                    c->exposure = tag_of(item->node, R_VISIBILITY);
                    read_bounds(c, item->value.record->generics, 0);
                    c->exposure = V_PRIVATE;
                }
            }
        }
    }
    // A field can use a constant of its own type or a type supplied by an impl.
    collect_functions(c);
    resolve_impls(c);
    Function *drop = method_named(checked, (Type){.kind = MUT_PTR}, "drop_in_place");
    if (drop) {
        signature(checked, drop);
        if (drop->intrinsic == PTR_DROP) {
            checked->drop_in_place = drop;
        }
    }
    concrete_layouts(c, records);
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->syntax = &m->syntax;
            c->module = m;
            for (Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
                    const Generics g = item->value.record->generics;
                    if (g.count) {
                        (void)declared_type(c, item, item->node);
                    }
                    collect_defaults(checked, item->value.record);
                    for (size_t i = 0; i < g.count; i++) {
                        if (child(g.params[i]->node, R_DEFAULT)) {
                            (void)default_type(c, item, g.params[i]);
                        }
                    }
                }
            }
        }
    }
    analyze_regions(program);
    check_argument_uses(c);
    for (Function *f = checked->functions; f; f = f->next) {
        if ((f->node->kind == N_FN || f->node->kind == N_TEST) &&
            (child(f->node, R_GENERICS) || child(f->node, R_USES)) && !f->package->embedded &&
            !f->qualified) {
            Checker header = signature_context(checked, f);
            function_bounds(&header, f);
        }
    }
    if (!check_lang_shapes(checked)) {
        return false;
    }
    for (Package *p = program->first; p; p = p->following) {
        if (p->embedded) {
            continue;
        }
        for (Module *m = p->modules; m; m = m->next) {
            c->module = m;
            c->syntax = &m->syntax;
            for (Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind != N_COMPTIME_LET) {
                    continue;
                }
                if (type_name(item)) {
                    (void)named_type(c, item, item->node);
                }
            }
        }
    }
    for (Function *f = checked->functions; f; f = f->next) {
        if (f->node->kind != N_COMPTIME_LET && (f->trait || f->implementation)) {
            signature(checked, f);
        }
    }
    verify_traits(c);
    check_type_uses(c);
    const Lang builtins[] = {LI_RUNTIME_COPY, LI_PANIC_AT, LI_ASSERT_FAILED_AT, LI_SHOW_PIECE};
    for (size_t i = 0; i < sizeof(builtins) / sizeof(*builtins); i++) {
        const Item *item = checked->lang.items[builtins[i]];
        if (item && item->module->scope->package->embedded) {
            signature(checked, item->value.function);
        }
    }
    collect_markers(checked);
    compute_conditions(c);
    check_bodies(checked, checked->functions);
    validate_markers(c);
    for (const DefaultTaken *taken = checked->defaults; taken; taken = taken->next) {
        Function *method = taken->method;
        const Implementation *impl = taken->impl;
        if (!method->reflecting || method->invalid ||
            method->generics.count != impl->header.args.count) {
            continue;
        }
        Generics args = method->generics;
        args.args = impl->header.args.args;
        Function *f = function_instance(c->arena, method, args);
        if (f->index == SIZE_MAX) {
            f->default_of = impl;
            f->called_at = impl->header.at;
            enqueue(checked, f);
            (void)instantiate_body(checked, f);
            check_bodies(checked, f->next);
        }
    }
    start_entries(checked);
    return true;
}

void check_bodies(Checked *checked, Function *first) {
    for (Function *f = first; f; f = f->next) {
        if (!f->origin) {
            check_body(checked, f);
        }
    }
}
void finish_body(Checked *checked, Function *f) {
    *checked->body_tail = f;
    checked->body_tail = &f->next_body;
    for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
        if (f->invalid) {
            inner->invalid = true;
        }
        *checked->body_tail = inner;
        checked->body_tail = &inner->next_body;
    }
}
void check_body(Checked *checked, Function *f) {
    if (f->body || f->mir || f->checking) {
        return;
    }
    Checker context = {.checked = checked,
                       .arena = checked->program->arena,
                       .module = f->module,
                       .syntax = &f->module->syntax};
    Checker *c = &context;
    if (f->constant) {
        compute_item(c, f->constant->item, f->node);
        return;
    }
    signature(checked, f);
    const Node *body = child(f->node, R_BODY);
    if (f->missing_body) {
        missing_body(c->syntax, f->node);
        f->invalid = true;
        return;
    }
    if (!f->result.name || !body || f->unread_signature) {
        return;
    }
    // What is wrong with the fields of an instance is told of where a body takes or gives one.
    (void)whole_record(f->result);
    for (size_t i = 0; i < f->arity; ++i) {
        (void)whole_record(f->params[i].type);
    }
    f->checking = true;
    c->function = f;
    c->generics = f->generics;
    c->syntax = &f->module->syntax;
    c->module = f->module;
    if (f->generics.count && !f->origin && reflects(c, body)) {
        f->checking = false;
        f->reflecting = true;
        return;
    }
    if (f->origin) {
        f->reflecting = f->origin->reflecting;
    }
    c->history = c->bindings = f->arity ? &f->params[f->arity - 1] : NULL;
    const size_t before = c->syntax->error_count;
    const Expect usage = f->result.kind == UNIT      ? DISCARD
                         : f->result.kind == UNKNOWN ? INVALID_HINT
                                                     : RETURNED;
    f->body = check_as(c, body, f->result, usage);
    settle_body(c);
    for (Function *inner = f->first_closure; inner; inner = inner->next_closure) {
        if (inner->callable.threads != LOCAL_ONLY && inner->params[0].type.kind != UNKNOWN) {
            const Type env = inner->params[0].type;
            (void)check_threads(c, inner->node, without_reference(env), inner->callable.threads);
        }
    }
    if (before != c->syntax->error_count) {
        f->invalid = true;
    } else if (!f->reflecting && !f->invalid && f->package->built) {
        warn_unread_results(c);
    }
    f->checking = false;
    finish_body(checked, f);
}
