#include "integer.h"
#include "sema/program/ty.h"

uint64_t mask_of(Type type) {
    return type.bits == 64 ? UINT64_MAX : ((UINT64_C(1) << type.bits) - 1);
}

uint64_t stored_bits(Type type, uint64_t value) {
    return negative(type, value) ? value | ~mask_of(type) : value;
}

bool negative(Type type, uint64_t value) {
    return type.kind == SIGNED && value > (mask_of(type) >> 1U);
}
