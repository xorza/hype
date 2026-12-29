#include "inference.h"
#include "sema/mir/lower.h"
#include "sema/types/dynamic.h"
#include <assert.h>

typedef struct {
    unsigned width, precision;
    bool has_width, zeros, fixed, hex;
} Format;

typedef enum {
    P_TEXT,
    P_SIGNED,
    P_UNSIGNED,
    P_HEX,
    P_F16,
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
        f->zeros = spec.data[at] == '0';
        at += f->zeros;
        /* One zero says it. */
        if ((at < spec.length && spec.data[at] == '0') || !digits(spec, &at, &f->width)) {
            return false;
        }
    }
    if (at < spec.length && spec.data[at] == '.') {
        f->fixed = true;
        ++at;
        if (!digits(spec, &at, &f->precision)) {
            return false;
        }
    } else if (at < spec.length && spec.data[at] == 'x') {
        f->hex = true;
        ++at;
    }
    return at == spec.length;
}

static bool is_number(PieceKind kind) {
    return kind >= P_SIGNED && kind <= P_FIXED;
}

/* How many fields the variant of a piece has. */
static size_t fields_of(PieceKind kind) {
    return kind == P_VALUE ? 1U : kind == P_FIXED ? 4U : is_number(kind) ? 3U : 2U;
}

static PieceKind piece_kind(Type type) {
    while (reference(type)) {
        type = *element_of(type);
    }
    switch (type.kind) {
    case STR_TYPE:
        return P_TEXT;
    case SIGNED:
        return P_SIGNED;
    case UNSIGNED:
        return P_UNSIGNED;
    case FLOAT:
        return type.bits == 16 ? P_F16 : type.bits == 32 ? P_F32 : P_F64;
    case BOOLEAN:
        return P_BOOL;
    case CHARACTER:
        return P_CHAR;
    default:
        return P_VALUE;
    }
}
bool lower_show(Checked *checked, Mir *mir, Instruction *call) {
    Function *f = call->data.call->callee;
    const Item *show = checked->lang.items[LI_SHOW_PIECE];
    if (!show || call->data.call->arity != 2 || f->arity != 2 || !reference(f->params[0].type)) {
        return false;
    }
    Function *render = show->value.function;
    if (render->invalid || render->arity != 2 || !reference(render->params[0].type)) {
        return false;
    }
    const Type ref = render->params[0].type;
    const Type part = *element_of(ref);
    const Type shown = *element_of(f->params[0].type);
    const PieceKind kind = piece_kind(shown);
    if (kind == P_VALUE || kind == P_TEXT || !record_if_any(part) ||
        record_of(part)->variant_count != P_COUNT) {
        return false;
    }
    const Variant *v = &record_of(part)->variants[kind];
    if (v->count != fields_of(kind)) {
        return false;
    }
    Arena *arena = checked->program->arena;
    Builder b = {.arena = arena, .mir = mir, .checked = checked};
    BasicBlock *block = fresh(&b);
    place(&b, block);
    Checker c = {.arena = arena,
                 .function = f,
                 .checked = checked,
                 .module = f->module,
                 .syntax = f->module->syntax};
    Operand value = pointed_to(arena, call->args[0]);
    const Type target = record_of(part)->members[v->start].type;
    if (!same_type(shown, target)) {
        Expr *convert = builtin_expr(&c, call->at->node, EXACT, target, NULL);
        const size_t wide = add_local(arena, mir, target, NULL);
        emit(&b, (Instruction){
                     .kind = INTRINSIC, .at = convert, .dest = wide, .args = (Operand[1]){value}});
        value = (Operand){.type = target, .slot = wide};
    }
    const size_t slot = add_local(arena, mir, part, NULL);
    Expr *part_expr = make_expr(&c, call->at->node, VARIANT, part, NULL);
    part_expr->value.variant = v;
    Operand *fields = NEW(arena, Operand, 3);
    fields[0] = value;
    fields[1] = (Operand){.type = primitive("usize"), .slot = SIZE_MAX};
    if (is_number(kind)) {
        const Type fill = record_of(part)->members[v->start + 2].type;
        const size_t spaces = add_local(arena, mir, fill, NULL);
        Expr *made = make_expr(&c, call->at->node, VARIANT, fill, NULL);
        made->value.variant = &record_of(fill)->variants[0];
        emit(&b, (Instruction){.kind = ASSEMBLE, .at = made, .dest = spaces});
        fields[2] = (Operand){.type = fill, .slot = spaces};
    }
    emit(&b, (Instruction){.kind = ASSEMBLE, .at = part_expr, .args = fields, .dest = slot});
    const size_t address = add_local(arena, mir, ref, NULL);
    Expr *borrowed = make_expr(&c, call->at->node, BORROW, ref, part_expr);
    emit(&b, (Instruction){.kind = ADDRESS,
                           .at = borrowed,
                           .args = (Operand[1]){{.type = part, .slot = slot}},
                           .dest = address});
    Operand *args = NEW(arena, Operand, 2);
    args[0] = (Operand){.type = ref, .slot = address};
    args[1] = call->args[1];
    emit(&b, (Instruction){.kind = INVOKE,
                           .at = call->at,
                           .args = args,
                           .dest = call->dest,
                           .target = call->target,
                           .data.call = &(Invocation){.callee = render, .arity = 2}});
    *call = (Instruction){.kind = GOTO, .target = block};
    return true;
}
static Expr *count(Checker *c, const Node *n, unsigned number) {
    Expr *e = make_expr(c, n, LITERAL, primitive("usize"), NULL);
    e->value.bits = number;
    return e;
}
static Expr *piece(Checker *c, const Node *n, Type type, PieceKind kind, Expr *value, Format fmt) {
    assert(record_if_any(type));
    const Variant *v = &record_of(type)->variants[kind];
    if (kind != P_VALUE) {
        Expr *width = count(c, n, fmt.width);
        value->next = width;
        width->label = &record_of(type)->members[v->start + 1];
        if (is_number(kind)) {
            const Member *field = &record_of(type)->members[v->start + 2];
            Expr *fill = make_variant(c, n, field->type, fmt.zeros ? 1 : 0, NULL);
            width->next = fill;
            fill->label = field;
            if (kind == P_FIXED) {
                fill->next = count(c, n, fmt.precision);
                fill->next->label = &record_of(type)->members[v->start + 3];
            }
        }
    }
    return make_variant(c, n, type, (size_t)kind, value);
}
static Expr *substitution(Checker *c, const Node *p, Type type) {
    assert(record_if_any(type));
    const Node *n = required(p, R_VALUE);
    Expr *value = check_as(c, n, unknown_type(), PLACE);
    const Type original = value->type;
    if (original.kind == UNKNOWN || original.kind == UNBOUND_INT ||
        original.kind == UNBOUND_FLOAT) {
        return NULL;
    }
    if (original.kind == INFER_TYPE) {
        type_needed(c, original, n);
        return NULL;
    }
    const Token *spec = token_of(p, R_SPEC);
    Format fmt = {0};
    PieceKind kind = piece_kind(original);
    if (spec) {
        if (!read_format(spelling(c->syntax, spec), &fmt)) {
            diagnose(c->syntax,
                     (Problem){.span = spec->span,
                               .text =
                                   "a format is a width, `5`, or `05` for zeros before a number, "
                                   "the digits after a float's point, `.2`, both, `8.2`, or "
                                   "base 16, `x`, with a width before it or none; a number of "
                                   "it is at most 65535"});
            return NULL;
        }
        const char *why = NULL;
        if (fmt.has_width && kind == P_VALUE) {
            why = "a width is for a number, a `bool`, a `char` and a text, and this is `";
        } else if (fmt.zeros && !is_number(kind)) {
            why = "zeros before a width are for a number, and this is `";
        } else if (fmt.fixed && kind != P_F16 && kind != P_F32 && kind != P_F64) {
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
        const Type target = record_of(type)->members[record_of(type)->variants[kind].start].type;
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
               !(value->type.kind == SHARED_REF && element_of(value->type)->kind == STR_TYPE)) {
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
        const Type target = record_of(type)->members[record_of(type)->variants[kind].start].type;
        if (!same_type(value->type, target)) {
            value = builtin_expr(c, n, EXACT, target, value);
        }
    }
    return piece(c, n, type, kind, value, fmt);
}
static Expr *text(Checker *c, const Node *n, Buffer decoded) {
    Expr *e = make_expr(c, n, LITERAL, reference_to(c->arena, SHARED_REF, primitive("Str")), NULL);
    e->value.text = (Text){.data = decoded.data, .length = decoded.length};
    return e;
}

static bool valid_shape(Type fmt, Type part) {
    if (!record_if_any(fmt) || record_of(fmt)->count != 1 || !record_if_any(part) ||
        record_of(part)->variant_count != P_COUNT) {
        return false;
    }
    for (size_t k = 0; k < P_COUNT; k++) {
        const Variant *v = &record_of(part)->variants[k];
        if (v->count != fields_of((PieceKind)k)) {
            return false;
        }
    }
    const Type last = record_of(part)->members[record_of(part)->variants[P_VALUE].start].type;
    return last.kind == SHARED_REF && element_of(last)->kind == DYN_TYPE;
}

Expr *check_string(Checker *c, const Node *n, Type want) {
    const Node *pieces = child(n, R_PIECES);
    bool formatted = is_lang(want, LI_FMT);
    for (const Node *p = pieces; p && !formatted; p = p->next) {
        formatted = p->kind == N_SUBST;
    }
    Type fmt = unknown_type(), part = unknown_type();
    if (formatted) {
        const Item *item = require_lang(c->syntax, &c->checked->lang, LI_FMT, span_of(n),
                                        "a literal with a substitution is");
        if (!item) {
            return make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
        fmt = declared_type(c, item);
        const Item *element = c->checked->lang.items[LI_PIECE];
        if (element) {
            part = declared_type(c, element);
        }
        if (!valid_shape(fmt, part)) {
            check_error(c, n, "the declared format has the wrong shape");
            return make_expr(c, n, LITERAL, unknown_type(), NULL);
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
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    Type array = array_of(c->arena, part, (Argument){.type = primitive("usize"), .bits = length});
    Expr *ref = borrow(c, n, make_expr(c, n, ARRAY, array, first), SHARED_REF);
    const Member *field = &record_of(fmt)->members[0];
    Expr *slice = make_expr(c, n, UNSIZE, field->type, ref);
    slice->label = field;
    return make_expr(c, n, STRUCT, fmt, slice);
}
