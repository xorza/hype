#include "float.h"
#include "scope.h"
#include <stdlib.h>
#include <string.h>

static const Type unit = {UNIT, 0, "()", NULL}, never = {NEVER, 0, "Never", NULL},
                  character = {CHARACTER, 32, "char", NULL}, boolean = {BOOLEAN, 1, "bool", NULL},
                  unknown = {UNKNOWN, 0, "?", NULL};
typedef struct Loop Loop;
struct Loop {
    bool breaks;
};
typedef struct {
    Checked *checked;
    Arena *arena;
    Function *function;
    Syntax *syntax;
    Binding *bindings, *history;
    Loop *loop;
    Module *module;
    size_t type_depth;
    bool in_unsafe;
    bool deferred;
} Checker;

static const char *text(Checker *c, const Token *at) {
    return copy_text(c->arena, spelling(c->syntax, at));
}
static void error(Checker *c, const Node *n, const char *message) {
    diagnose(c->syntax, (Problem){.span = span_of(n), .text = message});
}
static void named(Checker *c, const Token *at, const char *reason) {
    diagnose(c->syntax,
             (Problem){.span = at->span, .text = combine(c->arena, "`", text(c, at), reason)});
}
static void unsupported(Checker *c, const Node *n) {
    error(c, n, "the C bootstrap does not check this yet");
}
static bool integer(Type type) {
    return type.kind == UNSIGNED || type.kind == SIGNED;
}
static bool unbound(Type type) {
    return type.kind == UNBOUND_INT || type.kind == UNBOUND_FLOAT;
}
static bool numeric(Type type) {
    return integer(type) || type.kind == FLOAT || unbound(type);
}

static size_t count(const Node *nodes);
static const Member *find_member(Checker *c, Type type, const Token *at) {
    const char *name = text(c, at);
    const Member *field = member_of(type, name);
    if (field && field->declaration) {
        check_visibility(c->module, at, type.record->item->module, field->declaration, field->at);
    } else if (!field && type.kind != UNKNOWN) {
        const char *prefix = unbound(type) ? combine(c->arena, type.name, " has no field `", "")
                                           : combine(c->arena, "`", type.name, "` has no field `");
        diagnose(c->syntax,
                 (Problem){.span = at->span, .text = combine(c->arena, prefix, name, "`")});
    }
    return field;
}
static const char *field_name(Checker *c, const Node *n) {
    if (n->kind != N_LABELED) {
        error(c, n, "each field is written with its name, as `x: 0`, and `x:` is short for `x: x`");
        return NULL;
    }
    return text(c, n->first);
}
static void duplicate_field(Checker *c, const Token *at, const char *name) {
    diagnose(c->syntax,
             (Problem){.span = at->span,
                       .text = combine(c->arena, "the field `", name, "` is written twice")});
}
static Type read_type(Checker *c, const Node *n);
typedef enum { GIVEN, PLACE, RETURNED, DISCARD, INVALID_HINT } Expect;
static Expr *check_as(Checker *c, const Node *n, Type want, Expect expect);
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
    const size_t total = count(fields);
    Member *items = NEW(c->arena, Member, total);
    Expr **expressions = value ? (Expr **)NEW(c->arena, Expr *, total) : NULL;
    size_t length = 0;
    Expr **tail = value ? &value->first : NULL;
    for (const Node *field = fields; field; field = field->next) {
        const char *name = field_name(c, field);
        if (!name) {
            continue;
        }
        Member *m = &items[length];
        *m = (Member){.name = name, .at = field->first, .index = length};
        const Node *element = required(field, R_VALUE);
        if (value) {
            const Member *hint = member_of(want, name);
            Expr *item = check_expr(c, element, hint ? hint->type : unknown);
            expressions[length] = item;
            m->type = item->type;
            *tail = item;
            tail = &item->next;
        } else {
            m->type = read_type(c, element);
        }
        ++length;
    }
    if (!length) {
        return unknown;
    }
    qsort(items, length, sizeof(Member), member_order);
    // Inferred fields can double the expanded type at every binding.
    enum { NAME_LIMIT = 1024 * 1024 };
    size_t bytes = 0, storage = 0;
    bool valid = total == length;
    for (size_t i = 0; i < length; i++) {
        Member *m = &items[i];
        if (i && !strcmp(items[i - 1].name, m->name)) {
            duplicate_field(c, m->at, m->name);
            valid = false;
        }
        if (m->type.kind == UNKNOWN) {
            valid = false;
        }
        if (m->type.record && m->type.record->depth >= 256) {
            error(c, n, "the C bootstrap cannot lay out more than 256 nested aggregates");
            return unknown;
        }
        if (words(m->type) > UINT32_MAX - storage) {
            error(c, n, "this tuple exceeds the C bootstrap's layout limit");
            return unknown;
        }
        storage += words(m->type);
        bytes += strlen(m->name) + 4 + strlen(m->type.name);
        if (bytes > NAME_LIMIT) {
            error(c, n, "the expanded tuple type exceeds the C bootstrap's 1 MiB limit");
            return unknown;
        }
        if (value) {
            expressions[m->index]->label = m;
        }
    }
    return valid ? tuple_type(c->arena, items, length) : unknown;
}
static Type struct_type(Checker *c, const Item *item, const Node *at) {
    Record *record = item->value.record;
    const Type type = {STRUCT_TYPE, 0, item->name, record};
    if (record->state == COMPLETE) {
        return type;
    }
    if (record->state == READING) {
        error(c, at, combine(c->arena, "this field makes `", item->name, "` hold itself"));
        return unknown;
    }
    if (c->type_depth == 256) {
        error(c, at, "the C bootstrap cannot lay out more than 256 nested structs");
        return unknown;
    }
    record->state = READING;
    record->depth = 1;
    const Node *n = item->node;
    Checker inner = {.arena = c->arena,
                     .checked = c->checked,
                     .module = item->module,
                     .syntax = &item->module->syntax,
                     .type_depth = c->type_depth + 1};
    if (child(n, R_GENERICS) || child(n, R_ATTRIBUTES) || child(n, R_WHEN)) {
        unsupported(&inner, n);
    }
    const Node *members = child(n, R_MEMBERS);
    record->members = NEW(c->arena, Member, count(members));
    for (const Node *d = members; d; d = d->next) {
        if (d->kind != N_FIELD_DECL || required(d, R_NAME)->kind != N_NAME || child(d, R_DEFAULT) ||
            child(d, R_ATTRIBUTES)) {
            unsupported(&inner, d);
            continue;
        }
        const Token *token = required(d, R_NAME)->first;
        const char *name = text(&inner, token);
        check_name(inner.syntax, token, name);
        const Member *old = member_of(type, name);
        if (old) {
            redeclared(inner.syntax, token, name, old->at);
            continue;
        }
        Type field_type = read_type(&inner, required(d, R_TY));
        if (field_type.record && field_type.record->depth >= record->depth) {
            if (field_type.record->depth >= 256) {
                error(&inner, d, "the C bootstrap cannot lay out more than 256 nested aggregates");
                field_type = unknown;
            } else {
                record->depth = field_type.record->depth + 1;
            }
        }
        if (words(field_type) > UINT32_MAX - record->words) {
            error(&inner, d, "this struct exceeds the C bootstrap's layout limit");
            field_type = unknown;
        }
        const size_t i = record->count++;
        record->members[i] = (Member){.name = name,
                                      .at = token,
                                      .declaration = d,
                                      .index = i,
                                      .type = field_type,
                                      .offset = record->words};
        record->words += words(field_type);
    }
    if (!record->words) {
        record->words = 1;
    }
    record->state = COMPLETE;
    return type;
}

static Type read_type(Checker *c, const Node *n) {
    if (!n) {
        return unknown;
    }
    if (n->kind == N_TUPLE) {
        return tuple(c, n, NULL, unknown);
    }
    if (n->kind == N_UNIT) {
        return unit;
    }
    if (n->kind == N_PAREN) {
        return read_type(c, required(n, R_INNER));
    }
    if (n->kind == N_NAME) {
        const Type type = primitive(text(c, n->first));
        if (type.kind != UNKNOWN) {
            return type;
        }
    } else if (n->kind != N_FIELD) {
        unsupported(c, n);
        return unknown;
    }
    const Item *item = lookup_item(c->module, n);
    if (!item || !item->node) {
        return unknown;
    }
    if (item->node->kind == N_STRUCT) {
        return struct_type(c, item, n);
    }
    error(c, n, "expected a type");
    return unknown;
}
static void mismatch(Checker *c, const Node *n, Type want, const char *found) {
    const char *prefix = combine(c->arena, "expected `", want.name, "`, found ");
    error(c, n, combine(c->arena, prefix, found, ""));
}
static void require_type(Checker *c, const Node *n, Type want, Type actual) {
    if (unbound(want) || unbound(actual) || want.kind == UNKNOWN || actual.kind == UNKNOWN ||
        actual.kind == NEVER || same_type(want, actual)) {
        return;
    }
    mismatch(c, n, want, combine(c->arena, "`", actual.name, "`"));
}

static size_t count(const Node *nodes) {
    size_t total = 0;
    for (const Node *n = nodes; n; n = n->next) {
        total++;
    }
    return total;
}
static Expr *make(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first) {
    Expr *e = NEW(c->arena, Expr, 1);
    *e = (Expr){.kind = kind, .type = type, .node = n, .first = first};
    return e;
}
static Binding *lookup(const Checker *c, const char *name) {
    for (Binding *b = c->bindings; b; b = b->outer) {
        if (!strcmp(name, b->name)) {
            return b;
        }
    }
    return NULL;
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
static Expr *literal(Checker *c, const Node *n, Type want, Expect expect, Sign sign) {
    const Node *token = sign == NEGATIVE ? required(n, R_OPERAND) : n;
    const Number parsed = number(c, token);
    const Type type = parsed.suffix.kind == UNKNOWN ? want : parsed.suffix;
    const bool floating = token->kind == N_FLOAT || parsed.suffix.kind == FLOAT;
    const Type inferred = floating ? (Type){UNBOUND_FLOAT, 0, "a float", NULL}
                                   : (Type){UNBOUND_INT, 0, "an integer", NULL};
    if (type.kind == UNKNOWN && expect == INVALID_HINT) {
        return make(c, n, LITERAL, unknown, NULL);
    }
    if (type.kind == UNKNOWN || (type.kind == UNIT && expect == DISCARD)) {
        error(c, n, "a number needs a type here: a suffix, as `5_i32`, or a place that states one");
        return make(c, n, LITERAL, inferred, NULL);
    }
    if (unbound(type)) {
        if (type.kind != inferred.kind) {
            error(c, n,
                  combine(c->arena, combine(c->arena, "expected ", type.name, ", found "),
                          inferred.name, ""));
        }
        return make(c, n, LITERAL, inferred, NULL);
    }
    if (floating ? type.kind != FLOAT : !integer(type)) {
        mismatch(c, n, type, inferred.name);
        return make(c, n, LITERAL, unknown, NULL);
    }
    Expr *e = make(c, n, LITERAL, type, NULL);
    bool fits = false;
    if (floating) {
        char *digits = copy_text(c->arena, parsed.digits);
        size_t len = 0;
        for (size_t i = 0; i < parsed.digits.length; ++i) {
            if (digits[i] != '_') {
                digits[len++] = digits[i];
            }
        }
        digits[len] = 0;
        fits = parse_float(type.bits, digits, &e->value.bits);
        if (sign == NEGATIVE) {
            e->value.bits ^= UINT64_C(1) << (type.bits - 1);
        }
    } else {
        fits = integer_bits(parsed, sign, type, &e->value.bits);
    }
    if (!fits) {
        error(c, n, combine(c->arena, "this number does not fit `", type.name, "`"));
    }
    return e;
}

static bool arguments(Checker *c, const Node *n, size_t arity) {
    const size_t actual = count(child(n, R_ARGS));
    if (actual == arity) {
        return true;
    }
    Buffer msg = {.arena = c->arena};
    write_string(&msg, "expected ");
    decimal(&msg, arity);
    write_string(&msg, arity == 1 ? " argument, found " : " arguments, found ");
    decimal(&msg, actual);
    repeat(&msg, 0, 1);
    error(c, n, msg.data);
    return false;
}
static Expr *argument(Checker *c, const Node *n, Type type) {
    if (n->kind == N_LABELED) {
        error(c, n, "a call does not name its arguments");
        n = required(n, R_VALUE);
    }
    return check_expr(c, n, type);
}
static Expr *builtin(Checker *c, const Node *n, Builtin op, Type result, Expr *value) {
    Expr *e = make(c, n, BUILTIN, result, value);
    e->value.builtin = op;
    return e;
}
static Expr *no_method(Checker *c, const Node *n, Type type, const Token *at) {
    if (type.kind != UNKNOWN && !unbound(type)) {
        const char *start = combine(c->arena, "`", type.name, "` has no method `");
        diagnose(c->syntax,
                 (Problem){.span = at->span, .text = combine(c->arena, start, text(c, at), "`")});
    }
    return make(c, n, CALL, unknown, NULL);
}
static Expr *conversion(Checker *c, const Node *n, const Node *base, Type to, Builtin op) {
    if (!arguments(c, n, 1)) {
        return make(c, n, CALL, unknown, NULL);
    }
    const Node *arg = required(n, R_ARGS);
    Expr *value = argument(c, arg, unknown);
    const Type from = value->type;
    if (from.kind == UNKNOWN || unbound(from)) {
        return value;
    }
    if (to.kind == CHARACTER) {
        if (!integer(from)) {
            error(c, arg,
                  combine(c->arena, "a `char` is made of its number, an integer, and this is `",
                          from.name, "`"));
        }
    } else if (from.kind == CHARACTER) {
        if (op != EXACT || strcmp(to.name, "u32") != 0) {
            error(c, arg, "a `char` becomes a number by `u32.from` alone");
        }
    } else if (op == WRAPPING && (from.kind == FLOAT || to.kind == FLOAT)) {
        const bool target = to.kind == FLOAT;
        error(c, target ? base : arg,
              combine(c->arena, "`wrapping_from` keeps the low bits of an integer, and `",
                      target ? to.name : from.name, "` is a float"));
    } else if (!numeric(from)) {
        error(c, arg, combine(c->arena, "`from` converts a number, and this is `", from.name, "`"));
    }
    return builtin(c, n, op, to, value);
}
static Builtin method(Text name) {
    static const char *const methods[BUILTIN_COUNT] = {[EXACT] = "from",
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
static Binding *root_binding(const Expr *e) {
    while (e->kind == PROJECT) {
        e = e->first;
    }
    return e->kind == BINDING ? e->value.binding : NULL;
}
static Expr *method_call(Checker *c, const Node *n, const Node *callee, Type want) {
    const Node *base = required(callee, R_BASE);
    const Token *at = token_of(callee, R_NAME);
    const Text name = spelling(c->syntax, at);
    const Builtin op = method(name);
    if (base->kind == N_NAME) {
        const char *id = text(c, base->first);
        const Item *u = item_named(c->module, id);
        if (u && u->node && u->node->kind == N_FILE && !lookup(c, id)) {
            return NULL;
        }
        const Type to = primitive(id);
        if (to.kind != UNKNOWN && !lookup(c, id)) {
            if ((op == EXACT || op == WRAPPING) &&
                (numeric(to) || (to.kind == CHARACTER && op == EXACT))) {
                return conversion(c, n, base, to, op);
            }
            return no_method(c, n, to, at);
        }
    }
    const bool drop = equals(name, "drop");
    if (drop || equals(name, "move")) {
        Expr *value = check_as(c, base, unknown, PLACE);
        (void)arguments(c, n, 0);
        if (value->kind == BINDING || value->kind == PROJECT) {
            value = make(c, value->node, TAKE, value->type, value);
        } else if (!drop && value->type.kind != UNKNOWN) {
            error(c, base, "this value is in no place, and is given away without `.move()`");
        }
        return drop ? make(c, n, DROP, unit, value) : value;
    }
    const bool floating = op >= SQUARE_ROOT && op <= MUL_ADD;
    const bool wrapping = op >= WRAP_ADD && op <= WRAP_MUL;
    const Type hint_type =
        (wrapping && integer(want)) || (floating && want.kind == FLOAT) ? want : unknown;
    Expr *value = check_as(c, base, hint_type, PLACE);
    Type type = value->type;
    if (op == BUILTIN_COUNT || op == EXACT || op == WRAPPING ||
        (floating ? type.kind != FLOAT : !integer(type))) {
        return no_method(c, n, type, at);
    }
    if (!arguments(c, n, method_arity(op))) {
        return make(c, n, CALL, unknown, NULL);
    }
    if (op >= COUNT_ONES && op <= TRAILING_ZEROS) {
        if (type.kind == SIGNED) {
            type = primitive(combine(c->arena, "u", type.name + 1, ""));
            value = builtin(c, n, WRAPPING, type, value);
        }
        Expr *result = builtin(c, n, op, type, value);
        return type.bits == 32 ? result : builtin(c, n, WRAPPING, primitive("u32"), result);
    }
    Expr *tail = value;
    for (const Node *arg = child(n, R_ARGS); arg; arg = arg->next) {
        tail->next = argument(c, arg, type);
        tail = tail->next;
    }
    return builtin(c, n, op, type, value);
}
static Expr *construct(Checker *c, const Node *n, Type type) {
    Expr *value = make(c, n, STRUCT, type, NULL);
    const Record *record = type.record;
    bool *seen = NEW(c->arena, bool, record->count);
    memset(seen, 0, record->count * sizeof(*seen));
    Expr **tail = &value->first;
    bool valid = true;
    for (const Node *arg = child(n, R_ARGS); arg; arg = arg->next) {
        const char *name = field_name(c, arg);
        if (!name) {
            valid = false;
            continue;
        }
        const Member *field = find_member(c, type, arg->first);
        if (!field) {
            valid = false;
            continue;
        }
        if (seen[field->index]) {
            duplicate_field(c, arg->first, name);
            valid = false;
            continue;
        }
        seen[field->index] = true;
        *tail = check_expr(c, required(arg, R_VALUE), field->type);
        (*tail)->label = field;
        tail = &(*tail)->next;
    }
    if (valid) {
        for (size_t i = 0; i < record->count; i++) {
            if (!seen[i]) {
                error(c, n,
                      combine(c->arena, "the field `", record->members[i].name, "` is missing"));
            }
        }
    }
    return value;
}
static Expr *call(Checker *c, const Node *n, Type want) {
    const Node *callee = required(n, R_CALLEE);
    while (callee->kind == N_PAREN) {
        callee = required(callee, R_INNER);
    }
    if (callee->kind == N_FIELD) {
        Expr *result = method_call(c, n, callee, want);
        if (result) {
            return result;
        }
    }
    if ((callee->kind != N_NAME && callee->kind != N_FIELD) ||
        (callee->kind == N_NAME && lookup(c, text(c, callee->first)))) {
        error(c, callee, "expected a function");
        return make(c, n, CALL, unknown, NULL);
    }
    const Item *item = lookup_item(c->module, callee);
    if (!item || !item->node) {
        return make(c, n, CALL, unknown, NULL);
    }
    if (item->node->kind == N_STRUCT) {
        return construct(c, n, struct_type(c, item, callee));
    }
    if (item->node->kind != N_FN) {
        error(c, callee, "expected a function");
        return make(c, n, CALL, unknown, NULL);
    }
    Function *f = item->value.function;
    if (tag_of(f->node, R_SAFETY) == V_UNSAFE && !c->in_unsafe) {
        error(c, n, "an `unsafe fn` is called in an `unsafe` block");
    }
    if (!f->result.name || !arguments(c, n, f->arity)) {
        return make(c, n, CALL, unknown, NULL);
    }
    Expr *e = make(c, n, CALL, f->result, NULL);
    e->value.callee = f;
    Expr **tail = &e->first;
    size_t index = 0;
    for (const Node *a = child(n, R_ARGS); a; a = a->next) {
        *tail = argument(c, a, f->params[index++].type);
        tail = &(*tail)->next;
    }
    return e;
}

static Type hint(Checker *c, const Node *n) {
    if (n->kind == N_NAME) {
        const Binding *b = lookup(c, text(c, n->first));
        if (b) {
            return b->type;
        }
    }
    if (n->kind == N_CHAR) {
        return character;
    }
    if (n->kind == N_PAREN) {
        return hint(c, required(n, R_INNER));
    }
    if (n->kind == N_UNARY) {
        return hint(c, required(n, R_OPERAND));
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
    if (n->kind == N_CALL && required(n, R_CALLEE)->kind == N_NAME) {
        const Item *item = item_named(c->module, text(c, n->first));
        if (item && item->node && item->node->kind == N_FN && item->value.function->result.name) {
            return item->value.function->result;
        }
    }
    return unknown;
}
static Expr *binary_expr(Checker *c, const Node *n, Type want) {
    const Tag op = tag_of(n, R_OP);
    const Node *left = required(n, R_LHS), *right = required(n, R_RHS);
    const bool compare = op >= V_EQ && op <= V_GE;
    const bool logic = op == V_AND || op == V_OR;
    const bool assign = op >= V_ASSIGN;
    Type expected = logic ? boolean : !compare && !assign && numeric(want) ? want : unknown;
    if (expected.kind == UNKNOWN && !logic && hint(c, left).kind == UNKNOWN) {
        const Type other = hint(c, right);
        if (numeric(other)) {
            expected = other;
        }
    }
    Expr *lhs = check_as(c, left, expected, assign ? PLACE : GIVEN);
    Expr *rhs = check_expr(c, right, logic ? boolean : lhs->type);
    lhs->next = rhs;
    if (assign && lhs->type.kind != UNKNOWN) {
        Binding *b = root_binding(lhs);
        if (!b) {
            error(c, left, "this cannot be assigned to");
        } else if (!b->mutable) {
            diagnose(c->syntax,
                     (Problem){.span = span_of(left),
                               .text = combine(c->arena, "`", b->name, "` is not declared `mut`"),
                               .note_file = &c->syntax->file,
                               .note_span = b->at->span,
                               .note = "declared here"});
        }
    }
    const Tag operation = op > V_ASSIGN ? assignment_op(op) : op;
    const bool arithmetic =
        operation == V_ADD || operation == V_SUB || operation == V_MUL || operation == V_DIV;
    const Type type = lhs->type;
    if (!logic && op != V_ASSIGN && type.kind != UNKNOWN && type.kind != NEVER && !integer(type) &&
        type.kind != UNBOUND_INT && !(compare && type.kind == CHARACTER) &&
        !((compare || arithmetic) && (type.kind == FLOAT || type.kind == UNBOUND_FLOAT)) &&
        !((op == V_EQ || op == V_NE) && type.kind == BOOLEAN)) {
        error(c, left, combine(c->arena, "this operator does not take `", type.name, "`"));
    }
    Expr *expr = make(c, n, BINARY, assign ? unit : compare || logic ? boolean : lhs->type, lhs);
    expr->value.op = op;
    return expr;
}
static Expr *check_block(Checker *c, const Node *n, Type want, Expect expect) {
    Binding *outer = c->bindings;
    Expr *block = make(c, n, BLOCK, unit, NULL);
    Expr **tail = &block->first;
    bool has_value = false;
    for (const Node *stmt = child(n, R_STATEMENTS); stmt; stmt = stmt->next) {
        const bool value = !stmt->next && stmt->kind != N_LET && stmt->kind != N_DEFER;
        has_value = value;
        Expr *e = check_as(c, stmt, value ? want : unit, value ? expect : DISCARD);
        *tail = e;
        tail = &e->next;
        if (value || e->type.kind == NEVER) {
            block->type = e->kind == UNPACK ? unit : e->type;
        }
    }
    c->bindings = outer;
    if (block->type.kind == UNIT && want.kind != UNIT && !has_value) {
        require_type(c, n, want, unit);
    }
    return block;
}
static Binding *bind_local(Checker *c, const Node *pat, Type type) {
    const Token *at = pat->kind == N_MUT_BIND ? token_of(pat, R_NAME) : pat->first;
    Binding *b = NEW(c->arena, Binding, 1);
    *b = (Binding){.name = text(c, at),
                   .at = at,
                   .type = type,
                   .mutable = pat->kind == N_MUT_BIND,
                   .outer = c->bindings};
    check_name(c->syntax, at, b->name);
    for (const Binding *older = c->history; older; older = older->previous) {
        if (!strcmp(older->name, b->name)) {
            b->occurrence = older->occurrence + 1;
            break;
        }
    }
    b->previous = c->history;
    c->history = b;
    c->bindings = b;
    return b;
}
static Expr *tuple_pattern(Checker *c, const Node *pat, Type type, const Binding *outer) {
    Expr *out = make(c, pat, TUPLE, type, NULL);
    if (type.kind == UNKNOWN) {
        return out;
    }
    if (type.kind != TUPLE_TYPE) {
        error(c, pat,
              combine(c->arena, "`", type.name, "` is no tuple, and this pattern matches one"));
        return out;
    }
    const Record *record = type.record;
    const Node **patterns = (const Node **)NEW(c->arena, const Node *, record->count);
    for (size_t i = 0; i < record->count; i++) {
        patterns[i] = NULL;
    }
    bool rest = false;
    for (const Node *field = child(pat, R_FIELDS); field; field = field->next) {
        if (field->kind == N_REST && !rest && !field->next) {
            rest = true;
            continue;
        }
        const char *name = field_name(c, field);
        if (!name) {
            continue;
        }
        const Member *m = find_member(c, type, field->first);
        if (!m) {
            continue;
        }
        if (patterns[m->index]) {
            duplicate_field(c, field->first, name);
            continue;
        }
        patterns[m->index] = required(field, R_VALUE);
    }
    Expr **tail = &out->first;
    for (size_t i = 0; i < record->count; i++) {
        const Member *m = &record->members[i];
        const Node *binding = patterns[i];
        if (!binding) {
            if (!rest) {
                error(c, pat, combine(c->arena, "the field `", m->name, "` is missing"));
            }
            continue;
        }
        if (binding->kind == N_TUPLE) {
            *tail = tuple_pattern(c, binding, m->type, outer);
        } else if (binding->kind == N_WILDCARD) {
            *tail = make(c, binding, WILD, m->type, NULL);
        } else if (binding->kind == N_NAME || binding->kind == N_MUT_BIND) {
            *tail = make(c, binding, BINDING, m->type, NULL);
            Binding *b = bind_local(c, binding, m->type);
            (*tail)->value.binding = b;
            for (const Binding *prev = b->outer; prev != outer; prev = prev->outer) {
                if (!strcmp(prev->name, b->name)) {
                    const bool earlier = prev->at->span.start < b->at->span.start;
                    diagnose(
                        c->syntax,
                        (Problem){.span = earlier ? b->at->span : prev->at->span,
                                  .text = combine(c->arena, "`", b->name, "` is already declared"),
                                  .note_file = &c->syntax->file,
                                  .note_span = earlier ? prev->at->span : b->at->span,
                                  .note = "declared here"});
                    break;
                }
            }
        } else {
            unsupported(c, binding);
            continue;
        }
        (*tail)->label = m;
        tail = &(*tail)->next;
    }
    return out;
}
static Expr *check_inner(Checker *c, const Node *n, Type want, Expect expect) {
    switch (n->kind) {
    case N_BLOCK:
        return check_block(c, n, want, expect);
    case N_UNSAFE: {
        if (!c->function->package->manifest.unsafe_code) {
            diagnose(c->syntax, (Problem){.span = n->first->span,
                                          .text = "this package does not allow unsafe code: its "
                                                  "manifest has no `unsafe = true`"});
        }
        const bool previous = c->in_unsafe;
        c->in_unsafe = true;
        Expr *body = check_block(c, required(n, R_BODY), want, expect);
        c->in_unsafe = previous;
        return body;
    }
    case N_LET: {
        const Node *pat = required(n, R_PATTERN);
        if (pat->kind != N_NAME && pat->kind != N_MUT_BIND && pat->kind != N_TUPLE) {
            break;
        }
        const Node *annotation = child(n, R_TY);
        const Type ty = read_type(c, annotation);
        Expr *value = check_as(c, required(n, R_VALUE), ty,
                               annotation && ty.kind == UNKNOWN ? INVALID_HINT : GIVEN);
        const Type type = annotation ? ty : value->type;
        if (pat->kind == N_TUPLE) {
            Expr *shape = tuple_pattern(c, pat, type, c->bindings);
            shape->next = value;
            return make(c, n, UNPACK, type, shape);
        }
        Binding *b = bind_local(c, pat, type);
        Expr *e = make(c, n, LET, unit, value);
        e->value.binding = b;
        return e;
    }
    case N_TUPLE: {
        Expr *value = make(c, n, TUPLE, unknown, NULL);
        value->type = tuple(c, n, value, want);
        return value;
    }
    case N_FIELD: {
        Expr *base = check_as(c, required(n, R_BASE), unknown, PLACE);
        const Member *field = find_member(c, base->type, token_of(n, R_NAME));
        Expr *e = make(c, n, PROJECT, field ? field->type : unknown, base);
        e->value.member = field;
        return e;
    }
    case N_NAME: {
        Binding *b = lookup(c, text(c, n->first));
        if (!b && !item_named(c->module, text(c, n->first))) {
            named(c, n->first, "` is not declared");
        } else if (!b) {
            error(c, n, "expected a value");
        }
        Expr *e = make(c, n, BINDING, b ? b->type : unknown, NULL);
        e->value.binding = b;
        return e;
    }
    case N_PAREN:
        return check_inner(c, required(n, R_INNER), want, expect);
    case N_UNIT:
        return make(c, n, LITERAL, unit, NULL);
    case N_INT:
    case N_FLOAT:
        return literal(c, n, want, expect, POSITIVE);
    case N_CHAR: {
        Expr *e = make(c, n, LITERAL, character, NULL);
        e->value.bits = n->first->character;
        return e;
    }
    case N_TRUE:
    case N_FALSE: {
        Expr *e = make(c, n, LITERAL, boolean, NULL);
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
        if (op != V_NEG && op != V_NOT) {
            break;
        }
        Expr *arg = check_expr(c, operand, want);
        const Type type = arg->type;
        if (type.kind != UNKNOWN && type.kind != NEVER &&
            (op == V_NEG ? type.kind != SIGNED && type.kind != FLOAT && !unbound(type)
                         : !integer(type) && type.kind != UNBOUND_INT && type.kind != BOOLEAN)) {
            error(c, arg->node, combine(c->arena, "this operator does not take `", type.name, "`"));
        }
        Expr *e = make(c, n, UNARY, arg->type, arg);
        e->value.op = op;
        return e;
    }
    case N_BINARY:
        return binary_expr(c, n, want);
    case N_IF: {
        Expr *cond = check_expr(c, required(n, R_CONDITION), boolean);
        const Node *other = child(n, R_OTHERWISE);
        Type branch_type = other ? want : unit;
        if (other && branch_type.kind == UNKNOWN && hint(c, required(n, R_THEN)).kind == UNKNOWN) {
            const Type other_type = hint(c, other);
            if (numeric(other_type)) {
                branch_type = other_type;
            }
        }
        Expr *then = check_as(c, required(n, R_THEN), branch_type, other ? expect : DISCARD);
        cond->next = then;
        Type result = unit;
        if (other) {
            const Type expected =
                want.kind != UNKNOWN || then->type.kind == NEVER ? want : then->type;
            Expr *alt = check_as(c, other, expected, expect);
            then->next = alt;
            result = then->type.kind == NEVER ? alt->type : then->type;
        }
        return make(c, n, IF, result, cond);
    }
    case N_WHILE:
    case N_LOOP: {
        Expr *cond = n->kind == N_WHILE ? check_expr(c, required(n, R_CONDITION), boolean) : NULL;
        Loop *outer = c->loop;
        Loop loop = {0};
        c->loop = &loop;
        Expr *body = check_as(c, required(n, R_BODY), unit, DISCARD);
        c->loop = outer;
        if (cond) {
            cond->next = body;
        }
        return make(c, n, cond ? WHILE : LOOP, cond || loop.breaks ? unit : never,
                    cond ? cond : body);
    }
    case N_BREAK:
    case N_CONTINUE:
        if (!c->loop && c->deferred) {
            named(c, n->first, "` cannot leave a deferred call");
            return make(c, n, BREAK, never, NULL);
        }
        if (!c->loop) {
            error(c, n,
                  n->kind == N_BREAK ? "`break` is outside a loop"
                                     : "`continue` is outside a loop");
            return make(c, n, BREAK, never, NULL);
        }
        if (n->kind == N_BREAK) {
            c->loop->breaks = true;
        }
        return make(c, n, n->kind == N_BREAK ? BREAK : CONTINUE, never, NULL);
    case N_RETURN: {
        if (c->deferred) {
            diagnose(c->syntax, (Problem){.span = n->first->span,
                                          .text = "`return` cannot leave a deferred call"});
            return make(c, n, RETURN, never, NULL);
        }
        const Node *v = child(n, R_VALUE);
        if (!v) {
            require_type(c, n, c->function->result, unit);
        }
        Expr *value = v ? check_as(c, v, c->function->result, RETURNED) : NULL;
        return make(c, n, RETURN, never, value);
    }
    case N_DEFER: {
        const Node *call_node = required(n, R_VALUE);
        if (call_node->kind != N_CALL) {
            error(c, call_node, "`defer` takes a call");
            return make(c, n, DEFER, unit, NULL);
        }
        Loop *outer = c->loop;
        const bool deferred = c->deferred;
        c->loop = NULL;
        c->deferred = true;
        Expr *value = check_as(c, call_node, unit, DISCARD);
        c->deferred = deferred;
        c->loop = outer;
        return make(c, n, DEFER, unit, value);
    }
    default:
        break;
    }
    unsupported(c, n);
    return make(c, n, LITERAL, unknown, NULL);
}

static Expr *check_as(Checker *c, const Node *n, Type want, Expect expect) {
    Expr *e = check_inner(c, n, want, expect);
    if (e->kind == UNPACK || e->kind == BLOCK || (e->kind == IF && e->first->next->next)) {
        return e;
    }
    if (expect == DISCARD) {
        if (e->type.kind != UNIT && e->type.kind != UNKNOWN && e->type.kind != NEVER &&
            !unbound(e->type)) {
            error(c, n, "this value is not used: `.drop()` discards it");
        }
        return e;
    }
    if (expect != PLACE && (e->kind == BINDING || e->kind == PROJECT) && !copyable(e->type)) {
        if (expect == RETURNED) {
            e = make(c, e->node, TAKE, e->type, e);
        } else {
            error(
                c, e->node,
                combine(c->arena, "`", e->type.name, "` is not copyable: `.move()` gives it away"));
            e->type = unknown;
        }
    }
    require_type(c, n, want, e->type);
    return e;
}

static void declare(Checker *c, Function *f, size_t built) {
    const Node *n = f->node;
    const Token *at = token_of(n, R_NAME);
    const char *name = combine(c->arena, f->module->name, ".", f->name);
    char *qualified = copy_text(c->arena, (Text){name, strlen(name)});
    for (char *s = qualified; *s; s++) {
        if (*s == '/') {
            *s = '.';
        }
    }
    f->qualified = built == 1 && f->package->built
                       ? qualified
                       : combine(c->arena, f->package->manifest.name, "/", qualified);
    const bool main_function = !strcmp(f->name, "main") && !strcmp(f->module->name, "main");
    if (main_function && child(n, R_GENERICS)) {
        named(c, at, "` takes no generic parameters");
        return;
    }
    const bool external = tag_of(n, R_LINKAGE) == V_EXTERN;
    const bool unsafe_fn = tag_of(n, R_SAFETY) == V_UNSAFE;
    if (external && !unsafe_fn) {
        const Token *keyword = n->first;
        while (keyword < at && keyword->kind != T_EXTERN) {
            ++keyword;
        }
        diagnose(c->syntax,
                 (Problem){.span = keyword->span,
                           .text = "an external function is written `unsafe extern fn`"});
    }
    if (unsafe_fn && !f->package->manifest.unsafe_code) {
        diagnose(c->syntax, (Problem){.span = at->span,
                                      .text = "this package does not allow unsafe code: its "
                                              "manifest has no `unsafe = true`"});
    }
    if (external && child(n, R_BODY)) {
        error(c, child(n, R_BODY), "an `extern` function has no body");
    }
    if (token_of(n, R_VARIADIC) || child(n, R_FROM) || child(n, R_GENERICS) || child(n, R_USES) ||
        child(n, R_WHEN) || child(n, R_ATTRIBUTES)) {
        unsupported(c, n);
        return;
    }
    if (!external && !child(n, R_BODY)) {
        diagnose(c->syntax, (Problem){.span = at->span, .text = "this function has no body"});
    }
    f->result = child(n, R_RET) ? read_type(c, child(n, R_RET)) : unit;
    const Node *params = child(n, R_PARAMS);
    f->arity = count(params);
    f->params = NEW(c->arena, Binding, f->arity);
    for (size_t i = 0; i < f->arity; i++, params = params->next) {
        const Token *token = token_of(params, R_NAME);
        Binding *b = &f->params[i];
        *b = (Binding){.name = text(c, token),
                       .at = token,
                       .type = read_type(c, required(params, R_TY)),
                       .mutable = tag_of(params, R_MUTABILITY) == V_MUTABLE,
                       .outer = i ? &f->params[i - 1] : NULL,
                       .previous = i ? &f->params[i - 1] : NULL,
                       .slot = i + 1};
        check_name(c->syntax, token, b->name);
        for (Binding *other = b->outer; other; other = other->outer) {
            if (!strcmp(b->name, other->name)) {
                redeclared(c->syntax, token, b->name, other->at);
                break;
            }
        }
    }
    if (main_function && !external) {
        if (f->arity || (f->result.kind != UNIT && strcmp(f->result.name, "u8") != 0)) {
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = "`main` takes the heap, `heap: Heap`, or nothing, and "
                                       "returns nothing, a `u8` or a `Result` of either"});
        }
        if (f->package->built) {
            c->checked->entry = f;
        }
    }
}

void check(Checked *checked) {
    Program *program = checked->program;
    check_packages(program);
    Checker state = {.checked = checked, .arena = program->arena};
    Checker *c = &state;
    size_t built = 0;
    for (Package *p = program->packages; p; p = p->next) {
        if (p->built) {
            ++built;
        }
    }
    resolve(checked);
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->syntax = &m->syntax;
            c->module = m;
            for (Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind == N_STRUCT) {
                    (void)struct_type(c, item, item->node);
                }
            }
        }
    }
    for (Function *f = checked->functions; f; f = f->next) {
        c->syntax = &f->module->syntax;
        c->module = f->module;
        declare(c, f, built);
    }
    for (Function *f = checked->functions; f; f = f->next) {
        const Node *body = child(f->node, R_BODY);
        if (!f->result.name || !body) {
            continue;
        }
        c->function = f;
        c->syntax = &f->module->syntax;
        c->module = f->module;
        c->history = c->bindings = f->arity ? &f->params[f->arity - 1] : NULL;
        f->body = check_as(c, body, f->result, f->result.kind == UNIT ? DISCARD : RETURNED);
    }
}
