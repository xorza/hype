#include "dynamic.h"
#include "lower.h"
#include <assert.h>

static const Type unknown = {.name = "?"};

typedef struct {
    unsigned width, precision;
    bool has_width, fixed, hex;
} Format;

typedef enum {
    P_TEXT,
    P_SIGNED,
    P_UNSIGNED,
    P_HEX,
    P_F32,
    P_F64,
    P_FIXED,
    P_BOOL,
    P_CHAR,
    P_VALUE,
    P_COUNT
} PieceKind;

static bool digits(Text spec, size_t *offset, unsigned *value) {
    const size_t start = *offset;
    while (*offset < spec.length) {
        const char ch = spec.data[*offset];
        if (ch < '0' || ch > '9') {
            break;
        }
        *value = *value * 10U + (unsigned)(ch - '0');
        if (*value > UINT16_MAX) {
            return false;
        }
        ++*offset;
    }
    return *offset != start;
}

static bool read_format(Text spec, Format *f) {
    size_t at = 1;
    if (spec.length < 2) {
        return false;
    }
    if (spec.data[at] >= '0' && spec.data[at] <= '9') {
        f->has_width = true;
        if (!digits(spec, &at, &f->width)) {
            return false;
        }
    }
    if (at < spec.length && spec.data[at] == '.') {
        f->fixed = true;
        ++at;
        if (!digits(spec, &at, &f->precision)) {
            return false;
        }
    }
    if (at < spec.length && spec.data[at] == 'x') {
        f->hex = true;
        ++at;
    }
    return at == spec.length;
}

static PieceKind piece_kind(Type type) {
    while (reference(type)) {
        type = *type.element;
    }
    switch (type.kind) {
    case STR_TYPE:
        return P_TEXT;
    case SIGNED:
        return P_SIGNED;
    case UNSIGNED:
        return P_UNSIGNED;
    case FLOAT:
        return type.bits == 32 ? P_F32 : P_F64;
    case BOOLEAN:
        return P_BOOL;
    case CHARACTER:
        return P_CHAR;
    default:
        return P_VALUE;
    }
}
void show_method(Checked *checked, Function *f) {
    const Item *show = checked->lang.items[LI_SHOW_PIECE];
    if (!show || f->arity != 2 || !reference(f->params[0].type)) {
        return;
    }
    Function *render = show->value.function;
    if (render->invalid || render->arity != 2 || !reference(render->params[0].type)) {
        return;
    }
    const Type ref = render->params[0].type;
    const Type part = *ref.element;
    const Type shown = *f->params[0].type.element;
    const PieceKind kind = piece_kind(shown);
    if (kind == P_VALUE || kind == P_TEXT || !part.record ||
        part.record->variant_count != P_COUNT) {
        return;
    }
    const Variant *v = &part.record->variants[kind];
    if (v->count != 2) {
        return;
    }
    Arena *arena = checked->program->arena;
    Mir *mir = NEW(arena, Mir, 1);
    *mir = (Mir){0};
    f->mir = mir;
    Builder b = {.arena = arena, .mir = mir, .checked = checked, .function = f};
    for (size_t i = 0; i <= 2; i++) {
        add_local(arena, mir, i ? f->params[i - 1].type : f->result, NULL);
    }
    BasicBlock *first = fresh(&b);
    BasicBlock *last = fresh(&b);
    BasicBlock *block = fresh(&b);
    place(&b, first);
    jump(&b, block);
    place(&b, last);
    emit(&b, (Instruction){.kind = RET});
    place(&b, block);
    Checker c = {.arena = arena,
                 .function = f,
                 .checked = checked,
                 .module = f->module,
                 .syntax = &f->module->syntax};
    Operand value = pointed_to(arena, (Operand){.type = f->params[0].type, .slot = 1});
    const Type target = part.record->members[v->start].type;
    if (!same_type(shown, target)) {
        Expr *convert = builtin_expr(&c, f->node, EXACT, target, NULL);
        const size_t wide = add_local(arena, mir, target, NULL);
        emit(&b, (Instruction){.kind = INTRINSIC, .at = convert, .dest = wide, .left = value});
        value = (Operand){.type = target, .slot = wide};
    }
    const size_t slot = add_local(arena, mir, part, NULL);
    Expr *part_expr = make_expr(&c, f->node, VARIANT, part, NULL);
    part_expr->value.variant = v;
    Operand *fields = NEW(arena, Operand, 2);
    fields[0] = value;
    fields[1] = (Operand){.type = primitive("usize"), .slot = SIZE_MAX};
    emit(&b, (Instruction){.kind = ASSEMBLE, .at = part_expr, .args = fields, .dest = slot});
    const size_t address = add_local(arena, mir, ref, NULL);
    Expr *borrowed = make_expr(&c, f->node, BORROW, ref, part_expr);
    emit(&b, (Instruction){.kind = ADDRESS,
                           .at = borrowed,
                           .left = {.type = part, .slot = slot},
                           .dest = address});
    Operand *args = NEW(arena, Operand, 2);
    args[0] = (Operand){.type = ref, .slot = address};
    args[1] = (Operand){.type = f->params[1].type, .slot = 2, .moving = true};
    f->body = make_expr(&c, f->node, CALL, f->result, borrowed);
    f->body->value.callee = render;
    emit(&b, (Instruction){.kind = INVOKE,
                           .at = f->body,
                           .callee = render,
                           .args = args,
                           .arity = 2,
                           .dest = 0,
                           .target = last});
    finish_body(checked, f);
}
static Expr *count(Checker *c, const Node *n, unsigned number) {
    Expr *e = make_expr(c, n, LITERAL, primitive("usize"), NULL);
    e->value.bits = number;
    return e;
}
static Expr *piece(Checker *c, const Node *n, Type type, PieceKind kind, Expr *value, Format fmt) {
    assert(type.record);
    const Variant *v = &type.record->variants[kind];
    if (kind != P_VALUE) {
        Expr *width = count(c, n, fmt.width);
        value->next = width;
        width->label = &type.record->members[v->start + 1];
        if (kind == P_FIXED) {
            width->next = count(c, n, fmt.precision);
            width->next->label = &type.record->members[v->start + 2];
        }
    }
    return make_variant(c, n, type, kind, value);
}
static Expr *substitution(Checker *c, const Node *p, Type type) {
    assert(type.record);
    const Node *n = required(p, R_VALUE);
    Expr *value = check_as(c, n, unknown, PLACE);
    const Type original = value->type;
    if (original.kind == UNKNOWN || original.kind == UNBOUND_INT ||
        original.kind == UNBOUND_FLOAT) {
        return NULL;
    }
    const Token *spec = token_of(p, R_SPEC);
    Format fmt = {0};
    PieceKind kind = piece_kind(original);
    if (spec) {
        if (!read_format(spelling(c->syntax, spec), &fmt)) {
            diagnose(c->syntax,
                     (Problem){.span = spec->span,
                               .text = "a format is a width, `5`, the digits after a float's "
                                       "point, `.2`, both, `8.2`, or base 16, `x`, with a width "
                                       "before it or none; a number of it is at most 65535"});
            return NULL;
        }
        const char *why = NULL;
        if (fmt.has_width && kind == P_VALUE) {
            why = "a width is for a number, a `bool`, a `char` and a text, and this is `";
        } else if (fmt.fixed && kind != P_F32 && kind != P_F64) {
            why = "digits after the point are for a float, and this is `";
        } else if (fmt.hex && kind != P_SIGNED && kind != P_UNSIGNED) {
            why = "`x` is for an integer, and this is `";
        }
        if (why) {
            diagnose(c->syntax, (Problem){.span = spec->span,
                                          .text = combine(c->arena, why, original.name, "`")});
            return NULL;
        }
    }
    if (kind == P_VALUE) {
        const Type target = type.record->members[type.record->variants[kind].start].type;
        value = borrow(c, n, value, SHARED_REF);
        if (!same_type(value->type, target)) {
            if (unsized(original)) {
                value = borrow(c, n, value, SHARED_REF);
            }
            value = erase_reference(c, n, target, value);
        }
        if (value->type.kind == UNKNOWN) {
            return NULL;
        }
    } else {
        while (reference(value->type) &&
               !(value->type.kind == SHARED_REF && value->type.element->kind == STR_TYPE)) {
            value = deref(c, n, value);
        }
        if (value->type.kind == STR_TYPE) {
            value = borrow(c, n, value, SHARED_REF);
        }
        if (fmt.fixed) {
            kind = P_FIXED;
        } else if (fmt.hex) {
            if (kind == P_SIGNED) {
                const char *name = combine(c->arena, "u", value->type.name + 1, "");
                value = builtin_expr(c, n, WRAPPING, primitive(name), value);
            }
            kind = P_HEX;
        }
        const Type target = type.record->members[type.record->variants[kind].start].type;
        if (!same_type(value->type, target)) {
            value = builtin_expr(c, n, EXACT, target, value);
        }
    }
    return piece(c, n, type, kind, value, fmt);
}
static Expr *text(Checker *c, const Node *n, Buffer decoded) {
    Expr *e = make_expr(c, n, LITERAL, reference_to(c->arena, SHARED_REF, primitive("Str")), NULL);
    e->value.text = (Text){decoded.data, decoded.length};
    return e;
}

static bool valid_shape(Type fmt, Type part) {
    if (!fmt.record || fmt.record->count != 1 || !part.record ||
        part.record->variant_count != P_COUNT) {
        return false;
    }
    for (size_t k = 0; k < P_COUNT; k++) {
        const Variant *v = &part.record->variants[k];
        if (v->count != (k == P_VALUE ? 1U : k == P_FIXED ? 3U : 2U)) {
            return false;
        }
    }
    const Type last = part.record->members[part.record->variants[P_VALUE].start].type;
    return last.kind == SHARED_REF && last.element->kind == DYN_TYPE;
}

Expr *check_string(Checker *c, const Node *n, Type want) {
    const Node *pieces = child(n, R_PIECES);
    bool formatted = is_lang(want, LI_FMT);
    for (const Node *p = pieces; p && !formatted; p = p->next) {
        formatted = p->kind == N_SUBST;
    }
    Type fmt = unknown, part = unknown;
    if (formatted) {
        const Item *item = require_lang(c->syntax, &c->checked->lang, LI_FMT, span_of(n),
                                        "a literal with a substitution is");
        if (!item) {
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
        fmt = declared_type(c, item, n);
        const Item *element = c->checked->lang.items[LI_PIECE];
        if (element) {
            part = declared_type(c, element, n);
        }
        if (!valid_shape(fmt, part)) {
            check_error(c, n, "the declared format has the wrong shape");
            return make_expr(c, n, LITERAL, unknown, NULL);
        }
    }
    Buffer decoded = {.arena = c->arena};
    Expr *first = NULL, **tail = &first;
    size_t length = 0;
    bool valid = true;
    for (const Node *p = pieces;; p = p->next) {
        if (p && p->kind == N_STR_TEXT) {
            decode_piece(c->syntax, p->first, &decoded);
            continue;
        }
        if (p && p->kind == N_LINE_END) {
            repeat(&decoded, '\n', 1);
            continue;
        }
        if (!formatted) {
            return text(c, n, decoded);
        }
        if (decoded.length) {
            *tail = piece(c, n, part, P_TEXT, text(c, n, decoded), (Format){0});
            tail = &(*tail)->next;
            ++length;
            decoded = (Buffer){.arena = c->arena};
        }
        if (!p) {
            break;
        }
        Expr *value = substitution(c, p, part);
        if (value) {
            *tail = value;
            tail = &value->next;
            ++length;
        } else {
            valid = false;
        }
    }
    if (!valid) {
        return make_expr(c, n, LITERAL, unknown, NULL);
    }
    Type array = array_of(c->arena, part, (Argument){.type = primitive("usize"), .bits = length});
    Expr *ref = borrow(c, n, make_expr(c, n, ARRAY, array, first), SHARED_REF);
    const Member *field = &fmt.record->members[0];
    Expr *slice = make_expr(c, n, UNSIZE, field->type, ref);
    slice->label = field;
    return make_expr(c, n, STRUCT, fmt, slice);
}
