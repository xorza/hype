#include "format.h"
#include "expect.h"
#include "expr.h"
#include "fallible.h"
#include "inference.h"
#include "place.h"
#include "sema/hir/hir.h"
#include "sema/mir/lower_show.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/dynamic.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/literal.h"
#include "sema/resolve/record.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

typedef struct {
    unsigned width, precision;
    bool has_width, zeros, fixed, hex;
} Format;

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
        if (is_number_piece(kind)) {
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
    Expr *value = check_as(c, n, expects(unknown_type(), PLACE));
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
        } else if (fmt.zeros && !is_number_piece(kind)) {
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

Expr *check_string(Checker *c, const Node *n, Type want) {
    const Node *pieces = child(n, R_PIECES);
    bool formatted = is_lang(want, LI_FMT);
    for (const Node *p = pieces; p && !formatted; p = p->next) {
        formatted = p->kind == N_SUBST;
    }
    if (!formatted) {
        return plain_text(c, n);
    }
    const Item *item = require_lang(c->syntax, &c->checked->lang, LI_FMT, span_of(n),
                                    "a literal with a substitution is");
    if (!item) {
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    const Type fmt = declared_type(c, item);
    const Item *element = c->checked->lang.items[LI_PIECE];
    const Type part = element ? declared_type(c, element) : unknown_type();
    Buffer decoded = {.arena = c->arena};
    Expr *first = NULL, **tail = &first;
    size_t length = 0;
    bool valid = true;
    for (const Node *p = pieces;; p = p->next) {
        if (p && p->kind != N_SUBST) {
            add_piece(c, p, &decoded);
            continue;
        }
        if (decoded.length) {
            *tail = piece(c, n, part, P_TEXT, text_expr(c, n, decoded), (Format){0});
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
