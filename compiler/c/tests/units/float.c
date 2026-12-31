#include "sema/value/float.h"
#include "sema/value/decimal.h"
#include "units.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t bits(double value) {
    uint64_t word = 0;
    memcpy(&word, &value, sizeof word);
    return word;
}

static void expect(uint64_t input, uint64_t want) {
    const uint64_t got = narrow_half(input);
    if (got != want) {
        (void)fprintf(stderr,
                      "binary64 %016" PRIx64 " rounds to %04" PRIx64 ", expected %04" PRIx64 "\n",
                      input, got, want);
        abort();
    }
}

void hold_floats(void) {
    // Count in units of the least subnormal. The step doubles at each normal power of two
    // after the first. The last boundary is halfway from 65504 to 65536.
    uint64_t units = 0;
    for (uint64_t low = 0; low < 0x7c00; low++) {
        const uint64_t exponent = low >> 10U;
        const uint64_t step = exponent ? UINT64_C(1) << (exponent - 1) : 1;
        const uint64_t midpoint = bits((double)(2 * units + step) * 0x1p-25);
        const uint64_t exact = bits((double)units * 0x1p-24);
        for (uint64_t sign = 0; sign <= 0x8000; sign += 0x8000) {
            const uint64_t high = sign << 48U;
            expect(high | exact, sign | low);
            expect(high | (midpoint - 1), sign | low);
            expect(high | midpoint, sign | (low + (low & 1U)));
            expect(high | (midpoint + 1), sign | (low + 1));
        }
        units += step;
    }
    expect(F64_INFINITY, 0x7c00);
    expect(UINT64_C(0xfff0000000000000), 0xfc00);
    expect(F64_INFINITY + 1, 0x7e00);
    expect(UINT64_MAX, 0x7e00);
}
