#include "hir.h"
#include "base/arena.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "sema/value/decimal.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

uint64_t mask_of(Type type) {
    return type.bits == 64 ? UINT64_MAX : ((UINT64_C(1) << type.bits) - 1);
}
uint64_t stored_bits(Type type, uint64_t value) {
    return negative(type, value) ? value | ~mask_of(type) : value;
}
bool negative(Type type, uint64_t value) {
    return type.kind == SIGNED && value > (mask_of(type) >> 1U);
}

bool is_place(const Expr *value) {
    return value->kind == BINDING || value->kind == PROJECT || value->kind == DEREF ||
           value->kind == INDEX || value->kind == SLICE;
}
bool binds_loan(const Expr *bound) {
    const Type held = bound->value.binding->type;
    return reference(held) && same_type(*element_of(held), bound->type);
}
Expr *new_expr(Arena *arena, const Node *node, ExprKind kind, Type type, Expr *first) {
    assert(node);
    Expr *e = NEW(arena, Expr, 1);
    *e = (Expr){.kind = kind, .type = type, .node = node, .first = first};
    if (kind == IS || kind == ARM || kind == UNPACK) {
        e->value.arm = NEW(arena, MatchArm, 1);
        *e->value.arm = (MatchArm){0};
    }
    return e;
}
Tag assignment_op(Tag op) {
    static const Tag assignment[] = {
        [V_ADD_ASSIGN] = V_ADD,       [V_SUB_ASSIGN] = V_SUB,
        [V_MUL_ASSIGN] = V_MUL,       [V_DIV_ASSIGN] = V_DIV,
        [V_REM_ASSIGN] = V_REM,       [V_SHL_ASSIGN] = V_SHL,
        [V_SHR_ASSIGN] = V_SHR,       [V_BIT_AND_ASSIGN] = V_BIT_AND,
        [V_BIT_OR_ASSIGN] = V_BIT_OR, [V_BIT_XOR_ASSIGN] = V_BIT_XOR,
    };
    if (op <= V_ASSIGN || op > V_SHR_ASSIGN) {
        abort();
    }
    return assignment[op];
}
const char *op_name(Tag op) {
    static const char *const names[] = {
        [V_NEG] = "Neg",      [V_NOT] = "Not",        [V_MUL] = "Mul",        [V_DIV] = "Div",
        [V_REM] = "Rem",      [V_ADD] = "Add",        [V_SUB] = "Sub",        [V_SHL] = "Shl",
        [V_SHR] = "Shr",      [V_BIT_AND] = "BitAnd", [V_BIT_XOR] = "BitXor", [V_BIT_OR] = "BitOr",
        [V_EQ] = "Eq",        [V_NE] = "Ne",          [V_LT] = "Lt",          [V_LE] = "Le",
        [V_GT] = "Gt",        [V_GE] = "Ge",          [V_AND] = "And",        [V_OR] = "Or",
        [V_ASSIGN] = "Assign"};
    return names[op];
}

static void escaped(Buffer *out, uint32_t code, char quote) {
    if (code == (uint32_t)quote) {
        repeat(out, '\\', 1);
        repeat(out, quote, 1);
        return;
    }
    switch (code) {
    case '\0':
        write_string(out, "\\0");
        break;
    case '\t':
        write_string(out, "\\t");
        break;
    case '\r':
        write_string(out, "\\r");
        break;
    case '\n':
        write_string(out, "\\n");
        break;
    case '\\':
        write_string(out, "\\\\");
        break;
    default:
        if (hidden(code) || !cells(code)) {
            char s[12] = {0};
            const int n = snprintf(s, sizeof s, "\\u{%x}", (unsigned)code);
            if (n < 0 || (size_t)n >= sizeof s) {
                abort();
            }
            write_string(out, s);
        } else {
            write_scalar(out, code);
        }
    }
}
void show_text(Buffer *out, Text text) {
    repeat(out, '"', 1);
    for (size_t i = 0; i < text.length;) {
        const uint32_t code = scalar(text.data, &i);
        if (code == '$' && i < text.length && text.data[i] == '{') {
            repeat(out, '\\', 1);
        }
        escaped(out, code, '"');
    }
    repeat(out, '"', 1);
}
void show_literal(Buffer *out, Type type, uint64_t bits) {
    switch (type.kind) {
    case UNIT:
        write_string(out, "()");
        break;
    case BOOLEAN:
        write_string(out, bits ? "true" : "false");
        break;
    case CHARACTER:
        repeat(out, '\'', 1);
        escaped(out, (uint32_t)bits, '\'');
        repeat(out, '\'', 1);
        break;
    case FLOAT:
        show_float(out, type.bits, bits);
        break;
    case SIGNED:
    case UNSIGNED:
        if (negative(type, bits)) {
            repeat(out, '-', 1);
            bits = (0 - bits) & mask_of(type);
        }
        decimal(out, (size_t)bits);
        break;
    default:
        abort();
    }
}
static void show_binding(Buffer *out, const Binding *binding) {
    write_string(out, binding->name);
    if (binding->occurrence) {
        repeat(out, '#', 1);
        decimal(out, binding->occurrence);
    }
}

Type converted_type(const Expr *expr) {
    return expr->value.operation.op == FITS ? *expr->value.operation.target : expr->type;
}
const char *builtin_name(Builtin op) {
    static const char *const names[BUILTIN_COUNT] = {[EXACT] = "Exact",
                                                     [FITS] = "Fits",
                                                     [WRAPPING] = "Wrapping",
                                                     [WRAP_ADD] = "AddWrapping",
                                                     [WRAP_SUB] = "SubWrapping",
                                                     [WRAP_MUL] = "MulWrapping",
                                                     [COUNT_ONES] = "CountOnes",
                                                     [LEADING_ZEROS] = "LeadingZeros",
                                                     [TRAILING_ZEROS] = "TrailingZeros",
                                                     [SQUARE_ROOT] = "Sqrt",
                                                     [FLOOR] = "Floor",
                                                     [CEIL] = "Ceil",
                                                     [TRUNC] = "Trunc",
                                                     [MUL_ADD] = "MulAdd"};
    return names[op];
}
size_t method_arity(Builtin op) {
    if (op == MUL_ADD) {
        return 2;
    }
    return op >= WRAP_ADD && op <= WRAP_MUL ? 1 : 0;
}
static void binding_name(Buffer *out, const Binding *b) {
    if (b->mutable &&
        !(b->function && b->function->enclosing && b->slot && b->slot <= b->function->arity)) {
        write_string(out, "mut ");
    }
    show_binding(out, b);
    write_string(out, ": ");
    write_string(out, b->type.name);
}
static void show(Buffer *out, const Expr *expr, size_t indent, const char *label) {
    static const char *const names[] = {[LITERAL] = "Literal ",
                                        [GLOBAL] = "Comptime ",
                                        [PARAM_VALUE] = "Literal ",
                                        [BINDING] = "Binding ",
                                        [LET] = "Let ",
                                        [UNPACK] = "Let",
                                        [ARRAY] = "Array",
                                        [INDEX] = "Index",
                                        [SEQUENCE_LENGTH] = "Len",
                                        [SLICE] = "Slice",
                                        [UNSIZE] = "Unsize",
                                        [ERASE] = "Unsize",
                                        [OWN] = "Own",
                                        [CLOSURE] = "Closure",
                                        [UNMARK] = "Unmark",
                                        [IMPLEMENTATION] = "Implementation",
                                        [TO_POINTER] = "Pointer",
                                        [BOUND] = "Binding ",
                                        [ALTERNATIVE] = "Or",
                                        [MATCH] = "Match",
                                        [CHOSEN] = "Chosen ",
                                        [ARM] = "Arm",
                                        [IS] = "Is",
                                        [WILD] = "Wild",
                                        [TUPLE] = "Tuple",
                                        [STRUCT] = "Struct",
                                        [VARIANT] = "Variant ",
                                        [PROJECT] = "Field ",
                                        [DEREF] = "Deref",
                                        [BLOCK] = "Block",
                                        [CALL] = "Call ",
                                        [FUNCTION_ADDRESS] = "Function ",
                                        [CALL_FN] = "CallFn",
                                        [TAKE] = "Move",
                                        [DROP] = "Drop",
                                        [IF] = "If",
                                        [WHILE] = "While",
                                        [LOOP] = "Loop",
                                        [BREAK] = "Break",
                                        [CONTINUE] = "Continue",
                                        [RETURN] = "Return",
                                        [DEFER] = "Defer"};
    repeat(out, ' ', indent);
    write_string(out, label);
    if (expr->label) {
        write_string(out, expr->label->name);
        write_string(out, ": ");
    }
    if (expr->kind == STRUCT && expr->type.kind == UNIT) {
        write_string(out, "Unit");
    } else if ((expr->kind == CALL || expr->kind == CALL_FN) && expr->value.callee->waits) {
        write_string(out, expr->kind == CALL ? "Await " : "AwaitFn");
    } else if (expr->kind == BORROW) {
        write_string(out, expr->type.kind == MUT_REF ? "Ref mut" : "Ref");
    } else if (expr->kind == BUILTIN) {
        const Builtin op = expr->value.operation.op;
        if (op == EXACT || op == WRAPPING || op == FITS) {
            write_string(out, "Convert ");
            write_string(out, builtin_name(op));
            write_string(out, " to ");
            write_string(out, converted_type(expr).name);
        } else {
            write_string(out, builtin_name(op));
        }
    } else if (expr->kind == UNARY || expr->kind == BINARY) {
        Tag op = expr->value.op;
        if (op > V_ASSIGN) {
            write_string(out, "Assign ");
            op = assignment_op(op);
        }
        write_string(out, op_name(op));
    } else {
        write_string(out, names[expr->kind]);
    }
    switch (expr->kind) {
    case VARIANT:
        write_string(out, expr->value.variant->name);
        break;
    case CHOSEN:
        decimal(out, expr->value.chosen);
        break;
    case GLOBAL:
        write_string(out, expr->named->function->qualified);
        break;
    case PARAM_VALUE:
        write_string(out, expr->value.parameter->name);
        break;
    case LITERAL:
        if (reference(expr->type) || expr->type.kind == STR_TYPE) {
            show_text(out, expr->value.text);
        } else {
            show_literal(out, expr->type, expr->value.bits);
        }
        break;
    case PROJECT:
        write_string(out, expr->value.member->name);
        break;
    case BOUND: {
        const Binding *b = expr->value.binding;
        if (b->mutable) {
            write_string(out, "mut ");
        }
        if (binds_loan(expr)) {
            write_string(out, b->type.kind == MUT_REF ? "&mut " : "&");
        }
        show_binding(out, b);
        break;
    }
    case BINDING:
        show_binding(out, expr->value.binding);
        break;
    case LET:
        binding_name(out, expr->value.binding);
        break;
    case CALL:
    case FUNCTION_ADDRESS:
        write_string(out, expr->value.callee->name);
        break;
    default:
        break;
    }
    if (expr->kind != LET) {
        write_string(out, ": ");
        write_string(out, expr->type.name);
    }
    write_string(out, "\n");
    for (const Expr *item = expr->first; item; item = item->next) {
        if (expr->kind == CALL_FN && item == expr->first) {
            continue;
        }
        const char *prefix = "";
        if (expr->kind == BLOCK && !expr->value.statements_only && !item->next &&
            item->node->kind != N_COMPTIME_LET && item->kind != LET && item->kind != UNPACK &&
            item->kind != DEFER) {
            prefix = "value: ";
        }
        if (expr->kind == ARM && expr->value.arm->guard == item) {
            prefix = "guard: ";
        }
        if (expr->kind == WHILE) {
            prefix = item == expr->first ? "cond: " : "body: ";
        }
        if (expr->kind == IF) {
            prefix = item == expr->first         ? "cond: "
                     : item == expr->first->next ? "then: "
                                                 : "else: ";
        }
        if (expr->kind == UNPACK && item != expr->first && !item->next &&
            item != expr->first->next) {
            prefix = "else: ";
        }
        if (item != expr->first && expr->kind == INDEX) {
            prefix = "index: ";
        }
        if (item != expr->first && expr->kind == SLICE) {
            const Node *range = required(expr->node, R_INDEX);
            prefix = item == expr->first->next && child(range, R_START) ? "start: "
                     : expr->value.op == V_CLOSED                       ? "last: "
                                                                        : "end: ";
        }
        show(out, item, indent + 2, prefix);
    }
    if (expr->kind == CALL_FN) {
        assert(expr->first);
        show(out, expr->first, indent + 2, "");
    }
}
static void show_body(Buffer *out, const Function *f) {
    if (!f->body || (f->origin && !f->reflecting)) {
        return;
    }
    if (f->waits) {
        write_string(out, "async ");
    }
    write_string(out, f->qualified);
    write_string(out, "(");
    const size_t start = f->enclosing ? 1U : 0U;
    for (size_t i = start; i < f->arity; i++) {
        if (i != start) {
            write_string(out, ", ");
        }
        binding_name(out, &f->params[i]);
    }
    write_string(out, ") -> ");
    write_string(out, f->result.name);
    write_string(out, "\n");
    if (f->enclosing) {
        const Type env = f->params[0].type;
        const Record *r = record_of(without_reference(env));
        if (r->count) {
            write_string(out, "  captures ");
            for (size_t i = 0; i < r->count; i++) {
                const Member *m = &r->members[i];
                if (i) {
                    write_string(out, ", ");
                }
                if (!m->captured_by_value) {
                    write_string(out, m->type.kind == MUT_REF ? "&mut " : "&");
                }
                show_binding(out, m->capture);
            }
            write_string(out, "\n");
        }
    }
    show(out, f->body, 2, "");
}
static void dump_body(const Dumped *dumped, Buffer *out, const Function *f) {
    (void)dumped;
    if (f->enclosing) {
        return;
    }
    show_body(out, f);
    for (const Function *inner = f->first_closure; inner; inner = inner->next_closure) {
        show_body(out, inner);
    }
}
void dump_hir(const Checked *checked, Buffer *out) {
    const Dumped dumped = {.checked = checked};
    dump_bodies(&dumped, out, dump_body);
}
