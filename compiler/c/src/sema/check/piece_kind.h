#pragma once
#include "sema/program/ty.h"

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

bool is_number_piece(PieceKind kind);
PieceKind piece_kind(Type type);
