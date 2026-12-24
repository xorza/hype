#include "bytes.h"
#include <assert.h>

uint64_t read_bits(const unsigned char *src, size_t bytes) {
    assert(bytes <= 8);
    uint64_t value = 0;
    for (size_t i = 0; i < bytes; ++i) {
        value |= (uint64_t)src[i] << (8 * i);
    }
    return value;
}
void write_bits(unsigned char *dest, size_t bytes, uint64_t bits) {
    assert(bytes <= 8);
    for (size_t i = 0; i < bytes; ++i) {
        dest[i] = (unsigned char)(bits >> (8 * i));
    }
}
