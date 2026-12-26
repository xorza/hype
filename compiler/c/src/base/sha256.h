#pragma once
#include <stddef.h>

void sha256(const unsigned char *input, size_t length, unsigned char digest[32]);
