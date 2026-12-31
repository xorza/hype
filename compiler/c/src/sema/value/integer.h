#pragma once
#include "sema/program/ty.h"

uint64_t mask_of(Type type);
bool negative(Type type, uint64_t value);
uint64_t stored_bits(Type type, uint64_t value);
