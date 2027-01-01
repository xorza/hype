#include "piece_kind.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"

bool is_number_piece(PieceKind kind) {
    return kind >= P_SIGNED && kind <= P_FIXED;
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
