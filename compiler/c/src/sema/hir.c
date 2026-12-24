#include "float.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

uint64_t mask_of(Type type) {
    return type.bits == 64 ? UINT64_MAX : ((UINT64_C(1) << type.bits) - 1);
}
bool negative(Type type, uint64_t value) {
    return type.kind == SIGNED && value > (mask_of(type) >> 1U);
}

Tag assignment_op(Tag op) {
    switch (op) {
    case V_ADD_ASSIGN:
        return V_ADD;
    case V_SUB_ASSIGN:
        return V_SUB;
    case V_MUL_ASSIGN:
        return V_MUL;
    case V_DIV_ASSIGN:
        return V_DIV;
    case V_REM_ASSIGN:
        return V_REM;
    case V_SHL_ASSIGN:
        return V_SHL;
    case V_SHR_ASSIGN:
        return V_SHR;
    case V_BIT_AND_ASSIGN:
        return V_BIT_AND;
    case V_BIT_OR_ASSIGN:
        return V_BIT_OR;
    case V_BIT_XOR_ASSIGN:
        return V_BIT_XOR;
    default:
        abort();
    }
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

static void show_character(Buffer *out, uint32_t code) {
    repeat(out, '\'', 1);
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
    case '\'':
        write_string(out, "\\'");
        break;
    case '\\':
        write_string(out, "\\\\");
        break;
    default:
        if (hidden(code) || !cells(code)) {
            char s[12];
            const int n = snprintf(s, sizeof s, "\\u{%x}", (unsigned)code);
            if (n < 0 || (size_t)n >= sizeof s) {
                abort();
            }
            write_string(out, s);
        } else if (code < 128) {
            repeat(out, (char)code, 1);
        } else {
            const unsigned extra = code < 0x800 ? 1 : code < 0x10000 ? 2 : 3;
            char bytes[4];
            for (unsigned i = extra; i; i--) {
                bytes[i] = (char)(0x80U | (code & 63U));
                code >>= 6U;
            }
            bytes[0] = (char)((0xffU << (7 - extra)) | code);
            append(out, (Text){bytes, extra + 1});
        }
    }
    repeat(out, '\'', 1);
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
        show_character(out, (uint32_t)bits);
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

const char *builtin_name(Builtin op) {
    static const char *const names[BUILTIN_COUNT] = {[EXACT] = "Exact",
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
    if (b->mutable) {
        write_string(out, "mut ");
    }
    show_binding(out, b);
    write_string(out, ": ");
    write_string(out, b->type.name);
}
static void show(Buffer *out, const Expr *expr, size_t indent, const char *label) {
    static const char *const names[] = {[LITERAL] = "Literal ",
                                        [BINDING] = "Binding ",
                                        [LET] = "Let ",
                                        [UNPACK] = "Let",
                                        [WILD] = "Wild",
                                        [TUPLE] = "Tuple",
                                        [STRUCT] = "Struct",
                                        [PROJECT] = "Field ",
                                        [BLOCK] = "Block",
                                        [CALL] = "Call ",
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
    if (expr->kind == BUILTIN) {
        const Builtin op = expr->value.builtin;
        if (op == EXACT || op == WRAPPING) {
            write_string(out, "Convert ");
            write_string(out, builtin_name(op));
            write_string(out, " to ");
            write_string(out, expr->type.name);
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
    case LITERAL:
        show_literal(out, expr->type, expr->value.bits);
        break;
    case PROJECT:
        write_string(out, expr->value.member->name);
        break;
    case BINDING:
        show_binding(out, expr->value.binding);
        break;
    case LET:
        binding_name(out, expr->value.binding);
        break;
    case CALL:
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
        const char *prefix = "";
        if (expr->kind == BLOCK && !item->next && item->kind != LET && item->kind != UNPACK &&
            item->kind != DEFER) {
            prefix = "value: ";
        }
        if (expr->kind == WHILE) {
            prefix = item == expr->first ? "cond: " : "body: ";
        }
        if (expr->kind == IF) {
            prefix = item == expr->first         ? "cond: "
                     : item == expr->first->next ? "then: "
                                                 : "else: ";
        }
        show(out, item, indent + 2, prefix);
    }
}
void dump_hir(const Checked *checked, Buffer *out) {
    for (const Function *f = checked->functions; f; f = f->next) {
        if (!f->body || (!f->package->built && f->package == checked->program->core)) {
            continue;
        }
        write_string(out, f->qualified);
        write_string(out, "(");
        for (size_t i = 0; i < f->arity; i++) {
            if (i) {
                write_string(out, ", ");
            }
            binding_name(out, &f->params[i]);
        }
        write_string(out, ") -> ");
        write_string(out, f->result.name);
        write_string(out, "\n");
        show(out, f->body, 2, "");
    }
}
