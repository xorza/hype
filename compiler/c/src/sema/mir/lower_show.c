#include "lower_show.h"
#include "base/arena.h"
#include "builder.h"
#include "mir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/on_demand.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"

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
    Builder b = {.storage = arena, .checked = checked, .mir = mir, .at = call->at};
    BasicBlock *block = fresh(&b);
    place(&b, block);
    Operand *fields = NEW(arena, Operand, 3);
    fields[0] = pointed_to(arena, call->args[0]);
    const Type target = record_of(part)->members[v->start].type;
    if (!same_type(shown, target)) {
        const Operand wide = temporary(&b, target);
        emit(&b, (Instruction){.kind = INTRINSIC,
                               .type = target,
                               .dest = wide.slot,
                               .args = fields,
                               .data.builtin.op = EXACT});
        fields[0] = wide;
    }
    const Operand piece = temporary(&b, part);
    fields[1] = number_operand(primitive("usize"), 0);
    if (is_number_piece(kind)) {
        fields[2] = temporary(&b, record_of(part)->members[v->start + 2].type);
        emit(&b, (Instruction){.kind = ASSEMBLE,
                               .type = fields[2].type,
                               .dest = fields[2].slot,
                               .data.variant = &record_of(fields[2].type)->variants[0]});
    }
    emit(&b, (Instruction){.kind = ASSEMBLE,
                           .type = part,
                           .data.variant = v,
                           .args = fields,
                           .arg_count = v->count,
                           .dest = piece.slot});
    Operand *args = NEW(arena, Operand, 2);
    args[0] = temporary(&b, ref);
    args[1] = call->args[1];
    emit_loan(&b, args[0], piece);
    emit_call(&b, render, args, call->dest, call->target);
    *call = (Instruction){.kind = GOTO, .target = block};
    return true;
}
