#pragma once
#include <stddef.h>
#include <stdint.h>

uint64_t read_bits(const unsigned char *src, size_t bytes);
void write_bits(unsigned char *dest, size_t bytes, uint64_t bits);
