#pragma once
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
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

bool lower_show(Checked *checked, Mir *mir, Instruction *call);
bool is_number_piece(PieceKind kind);
PieceKind piece_kind(Type type);
