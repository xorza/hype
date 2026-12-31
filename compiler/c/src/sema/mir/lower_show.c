#include "lower_show.h"
#include "base/arena.h"
#include "lower.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/on_demand.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "syntax/node.h"

bool is_number_piece(PieceKind kind) {
    return kind >= P_SIGNED && kind <= P_FIXED;
}

/* How many fields the variant of a piece has. */
static size_t fields_of(PieceKind kind) {
    return kind == P_VALUE ? 1U : kind == P_FIXED ? 4U : is_number_piece(kind) ? 3U : 2U;
}

PieceKind piece_kind(Type type) {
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
    Function *f = call->data.call.callee;
    Function *render = lang_function(checked, LI_SHOW_PIECE);
    if (!render || call->arg_count != 2 || f->arity != 2 || !reference(f->params[0].type)) {
        return false;
    }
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
    Builder b = {.storage = arena, .mir = mir, .checked = checked};
    BasicBlock *block = fresh(&b);
    place(&b, block);
    const Node *node = call->at->node;
    Operand value = pointed_to(arena, call->args[0]);
    const Type target = record_of(part)->members[v->start].type;
    if (!same_type(shown, target)) {
        Expr *convert = new_expr(arena, node, BUILTIN, target, NULL);
        convert->value.operation.op = EXACT;
        const size_t wide = add_local(arena, mir, target, NULL);
        emit(&b, (Instruction){
                     .kind = INTRINSIC, .at = convert, .dest = wide, .args = (Operand[1]){value}});
        value = (Operand){.type = target, .slot = wide};
    }
    const size_t slot = add_local(arena, mir, part, NULL);
    Expr *part_expr = new_expr(arena, node, VARIANT, part, NULL);
    part_expr->value.variant = v;
    Operand *fields = NEW(arena, Operand, 3);
    fields[0] = value;
    fields[1] = (Operand){.type = primitive("usize"), .slot = SIZE_MAX};
    if (is_number_piece(kind)) {
        const Type fill = record_of(part)->members[v->start + 2].type;
        const size_t spaces = add_local(arena, mir, fill, NULL);
        Expr *made = new_expr(arena, node, VARIANT, fill, NULL);
        made->value.variant = &record_of(fill)->variants[0];
        emit(&b, (Instruction){.kind = ASSEMBLE, .at = made, .dest = spaces});
        fields[2] = (Operand){.type = fill, .slot = spaces};
    }
    emit(&b, (Instruction){.kind = ASSEMBLE,
                           .at = part_expr,
                           .args = fields,
                           .arg_count = v->count,
                           .dest = slot});
    const size_t address = add_local(arena, mir, ref, NULL);
    Expr *borrowed = new_expr(arena, node, BORROW, ref, part_expr);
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
                           .arg_count = 2,
                           .data.call.callee = render});
    *call = (Instruction){.kind = GOTO, .target = block};
    return true;
}
