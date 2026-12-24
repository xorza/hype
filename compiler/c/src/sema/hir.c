#include "hir.h"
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
static void binding_name(Buffer *out, const Binding *b) {
    if (b->mutable) {
        write_string(out, "mut ");
    }
    write_string(out, b->name);
    write_string(out, ": ");
    write_string(out, b->type.name);
}
static void show(Buffer *out, const Expr *expr, size_t indent, const char *label) {
    static const char *const names[] = {[LITERAL] = "Literal ",
                                        [BINDING] = "Binding ",
                                        [LET] = "Let ",
                                        [BLOCK] = "Block",
                                        [CALL] = "Call ",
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
    if (expr->kind == UNARY || expr->kind == BINARY) {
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
        if (expr->type.kind == UNIT) {
            write_string(out, "()");
        } else if (expr->type.kind == BOOLEAN) {
            write_string(out, expr->value.integer ? "true" : "false");
        } else if (negative(expr->type, expr->value.integer)) {
            write_string(out, "-");
            decimal(out, (size_t)((0 - expr->value.integer) & mask_of(expr->type)));
        } else {
            decimal(out, (size_t)expr->value.integer);
        }
        break;
    case BINDING:
        write_string(out, expr->value.binding->name);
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
    if (expr->kind == DROP && expr->first->kind == BINDING) {
        repeat(out, ' ', indent + 2);
        write_string(out, "Move: ");
        write_string(out, expr->first->type.name);
        write_string(out, "\n");
        indent += 2;
    }
    for (const Expr *item = expr->first; item; item = item->next) {
        const char *prefix = "";
        if (expr->kind == BLOCK && !item->next && item->kind != LET && item->kind != DEFER) {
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
        if (!f->package->built && f->package == checked->program->core) {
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
