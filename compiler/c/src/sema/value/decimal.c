#include "decimal.h"
#include "float.h"
#include "source/text.h"
#include <assert.h>
#include <stdlib.h>

// A binary64 rounding boundary is an integer of at most 54 bits times a power
// of two no smaller than -1075. Even (2^54-1)*5^1075 has only 768 digits.
// The largest denominator is 10^(768+323). Since 10^3 < 2^10, these words
// also hold its double and the normalized numerator.
enum { DIGITS = 768, WORDS = ((DIGITS + 324) * 10 / 3 + 31) / 32 };
typedef struct {
    uint32_t words[WORDS];
    size_t count;
} Wide;

static void set(Wide *n, uint64_t value) {
    n->words[0] = (uint32_t)value;
    n->words[1] = (uint32_t)(value >> 32U);
    n->count = n->words[1] ? 2U : value != 0;
}

static void scale(Wide *n, uint32_t factor, uint32_t add) {
    uint64_t carry = add;
    for (size_t i = 0; i < n->count; ++i) {
        carry += (uint64_t)n->words[i] * factor;
        n->words[i] = (uint32_t)carry;
        carry >>= 32U;
    }
    if (carry) {
        if (n->count == WORDS) {
            abort();
        }
        n->words[n->count++] = (uint32_t)carry;
    }
}
static void times_two_to(Wide *n, int exponent) {
    assert(exponent >= 0);
    while (exponent >= 31) {
        scale(n, UINT32_C(1) << 31U, 0);
        exponent -= 31;
    }
    if (exponent) {
        scale(n, UINT32_C(1) << (unsigned)exponent, 0);
    }
}

static void times_ten_to(Wide *n, int exponent) {
    assert(exponent >= 0);
    while (exponent >= 9) {
        scale(n, 1000000000, 0);
        exponent -= 9;
    }
    uint32_t factor = 1;
    for (int i = 0; i < exponent; i++) {
        factor *= 10;
    }
    if (factor > 1) {
        scale(n, factor, 0);
    }
}

static int highest_bit(uint64_t n) {
    assert(n);
    int bit = 0;
    while (n >>= 1U) {
        ++bit;
    }
    return bit;
}

static int top(const Wide *n) {
    assert(n->count);
    return (int)(n->count - 1) * 32 + highest_bit(n->words[n->count - 1]);
}

static int compare(const Wide *a, const Wide *b) {
    if (a->count != b->count) {
        return a->count > b->count ? 1 : -1;
    }
    for (size_t i = a->count; i > 0; --i) {
        if (a->words[i - 1] != b->words[i - 1]) {
            return a->words[i - 1] > b->words[i - 1] ? 1 : -1;
        }
    }
    return 0;
}

static void subtract(Wide *a, const Wide *b) {
    assert(a->count >= b->count);
    uint64_t borrow = 0;
    for (size_t i = 0; i < a->count; ++i) {
        const uint64_t x = a->words[i];
        const uint64_t y = (i < b->count ? b->words[i] : 0U) + borrow;
        a->words[i] = (uint32_t)(x - y);
        borrow = x < y;
    }
    assert(!borrow);
    while (a->count && !a->words[a->count - 1]) {
        --a->count;
    }
}

typedef struct {
    unsigned fraction;
    int least;
    uint64_t infinity;
} Binary;
static const Binary binary16 = {.fraction = 10, .least = -24, .infinity = UINT16_C(0x7c00)};
static const Binary single = {.fraction = 23, .least = -149, .infinity = UINT32_C(0x7f800000)};
static const Binary wide = {.fraction = 52, .least = -1074, .infinity = F64_INFINITY};
static const Binary *format(unsigned width) {
    if (width == 16) {
        return &binary16;
    }
    assert(width == 32 || width == 64);
    return width == 32 ? &single : &wide;
}

// The leading one of a normal significand adds one to its biased exponent.
// A carry from rounding can do the same, even at the end of the subnormals.
static uint64_t encode(const Binary *f, int power, uint64_t significand) {
    assert(power >= f->least);
    return ((uint64_t)(power - f->least) << f->fraction) + significand;
}

static uint64_t rounded(uint64_t value, int shift) {
    if (shift <= 0) {
        return value << (unsigned)-shift;
    }
    assert(shift < 64);
    const uint64_t half = UINT64_C(1) << (unsigned)(shift - 1);
    const uint64_t tail = value & (2 * half - 1);
    uint64_t kept = value >> (unsigned)shift;
    if (tail > half || (tail == half && (kept & 1U))) {
        kept++;
    }
    return kept;
}
uint64_t integer_float(unsigned width, uint64_t value) {
    if (!value) {
        return 0;
    }
    const Binary *f = format(width);
    const int shift = highest_bit(value) - (int)f->fraction;
    return encode(f, shift, rounded(value, shift));
}

FloatOverflow float_overflow(unsigned from, unsigned to) {
    assert(from > to);
    const Binary *src = format(from), *dest = format(to);
    // Half a unit below the next power of two. The exponent of 1 is the format's bias.
    const int bias = -dest->least - (int)dest->fraction + 1;
    const uint64_t next = encode(src, bias + 1 - (int)src->fraction, UINT64_C(1) << src->fraction);
    const uint64_t step = UINT64_C(1) << (src->fraction - dest->fraction - 1);
    return (FloatOverflow){.first = next - step, .infinity = src->infinity};
}

uint64_t narrow_half(uint64_t wide_bits) {
    const uint64_t sign = (wide_bits >> 48U) & 0x8000U;
    const uint64_t magnitude = wide_bits & (UINT64_MAX >> 1U);
    if (magnitude > F64_INFINITY) {
        return 0x7e00;
    }
    const int exponent = (int)(magnitude >> wide.fraction) - 1023;
    if (exponent > 15) {
        return sign | binary16.infinity;
    }
    if (exponent < binary16.least - 1) {
        return sign;
    }
    const uint64_t one = UINT64_C(1) << wide.fraction;
    const uint64_t significand = one | (magnitude & (one - 1));
    const int normal = exponent - (int)binary16.fraction;
    const int power = normal < binary16.least ? binary16.least : normal;
    const int shift = (int)wide.fraction + power - exponent;
    return sign | encode(&binary16, power, rounded(significand, shift));
}

static uint64_t nearest(const Binary *f, Wide *n, Wide *d, bool sticky) {
    int exponent = top(n) - top(d);
    if (exponent < 0) {
        times_two_to(n, -exponent);
    } else {
        times_two_to(d, exponent);
    }
    if (compare(n, d) < 0) {
        scale(n, 2, 0);
        --exponent;
    }
    if (exponent < f->least - 1) {
        return 0;
    }
    const int normal = exponent - (int)f->fraction;
    const int power = normal < f->least ? f->least : normal;
    uint64_t kept = 0;
    for (int bit = exponent; bit >= power; --bit) {
        kept <<= 1U;
        if (compare(n, d) >= 0) {
            subtract(n, d);
            ++kept;
        }
        scale(n, 2, 0);
    }
    const int halfway = compare(n, d);
    if (halfway > 0 || (halfway == 0 && (sticky || (kept & 1U)))) {
        ++kept;
    }
    return encode(f, power, kept);
}

bool parse_float(unsigned width, Text digits, uint64_t *bits) {
    *bits = 0;
    const Binary *f = format(width);
    Wide n = {0}, d = {0};
    size_t pos = 0;
    int64_t point = 0;
    int count = 0;
    bool fraction = false, sticky = false;
    // Source files have at most UINT32_MAX bytes. Once an exponent exceeds
    // that, no displacement of the point in the significand can cancel it.
    while (pos < digits.length) {
        const char c = digits.data[pos++];
        if (c == '_') {
            continue;
        }
        if (c == '.') {
            fraction = true;
            continue;
        }
        if (c == 'e' || c == 'E') {
            const bool negative_exponent = pos < digits.length && digits.data[pos] == '-';
            if (negative_exponent || (pos < digits.length && digits.data[pos] == '+')) {
                ++pos;
            }
            int64_t power = 0;
            for (; pos < digits.length; ++pos) {
                const char digit = digits.data[pos];
                if (digit == '_') {
                    continue;
                }
                if (digit < '0' || digit > '9') {
                    return false;
                }
                if (power <= (int64_t)UINT32_MAX + 324) {
                    power = power * 10 + (digit - '0');
                }
            }
            point += negative_exponent ? -power : power;
            break;
        }
        if (c < '0' || c > '9') {
            return false;
        }
        if (!fraction) {
            ++point;
        }
        if (!count && c == '0') {
            --point;
        } else if (count < DIGITS) {
            scale(&n, 10, (uint32_t)(c - '0'));
            ++count;
        } else {
            sticky = sticky || c != '0';
        }
    }
    if (!count || point <= -324) {
        return true;
    }
    if (point > 309) {
        return false;
    }
    set(&d, 1);
    const int power = (int)point - count;
    if (power < 0) {
        times_ten_to(&d, -power);
    } else {
        times_ten_to(&n, power);
    }
    *bits = nearest(f, &n, &d, sticky);
    return *bits < f->infinity;
}

static void write_digits(Buffer *out, Text digits, int exponent) {
    const size_t magnitude = (size_t)(exponent < 0 ? -exponent : exponent);
    if (exponent < -5 || exponent >= 16) {
        append(out, (Text){.data = digits.data, .length = 1});
        if (digits.length > 1) {
            repeat(out, '.', 1);
            append(out, (Text){.data = digits.data + 1, .length = digits.length - 1});
        }
        write_string(out, exponent < 0 ? "e-" : "e");
        decimal(out, magnitude);
    } else if (exponent < 0) {
        write_string(out, "0.");
        repeat(out, '0', magnitude - 1);
        append(out, digits);
    } else {
        const size_t whole = magnitude + 1;
        if (digits.length <= whole) {
            append(out, digits);
            repeat(out, '0', whole - digits.length);
            write_string(out, ".0");
        } else {
            append(out, (Text){.data = digits.data, .length = whole});
            repeat(out, '.', 1);
            append(out, (Text){.data = digits.data + whole, .length = digits.length - whole});
        }
    }
}

// In Dragon4 the first decimal inside the two rounding boundaries is shortest.
// At a power of two above the smallest normal, the lower boundary is closer.
void show_float(Buffer *out, unsigned width, uint64_t bits) {
    const Binary *f = format(width);
    const uint64_t sign = UINT64_C(1) << (width - 1);
    if ((bits & ~sign) > f->infinity) {
        write_string(out, "NaN");
        return;
    }
    if (bits & sign) {
        repeat(out, '-', 1);
        bits ^= sign;
    }
    if (!bits || bits == f->infinity) {
        write_string(out, bits ? "inf" : "0.0");
        return;
    }
    const int biased = (int)(bits >> f->fraction);
    const uint64_t leading = UINT64_C(1) << f->fraction;
    const uint64_t mantissa = (bits & (leading - 1)) + (biased ? leading : 0);
    const int power = f->least + (biased ? biased - 1 : 0) - 2;
    const bool even = !(mantissa & 1U);
    Wide value = {0}, unit = {0}, lower = {0}, upper = {0};
    set(&value, 4 * mantissa);
    set(&unit, 1);
    set(&lower, biased > 1 && mantissa == leading ? 1U : 2U);
    set(&upper, 2);
    if (power < 0) {
        times_two_to(&unit, -power);
    } else {
        times_two_to(&value, power);
        times_two_to(&lower, power);
        times_two_to(&upper, power);
    }
    int exponent = 0;
    while (compare(&value, &unit) < 0) {
        scale(&value, 10, 0);
        scale(&lower, 10, 0);
        scale(&upper, 10, 0);
        --exponent;
    }
    // The largest finite value has decimal exponent 308.
    while (exponent < 309) {
        Wide next = unit;
        scale(&next, 10, 0);
        if (compare(&value, &next) < 0) {
            break;
        }
        unit = next;
        ++exponent;
    }

    char digits[17] = {0};
    for (size_t i = 0; i < sizeof digits; i++) {
        char digit = '0';
        while (compare(&value, &unit) >= 0) {
            subtract(&value, &unit);
            ++digit;
        }
        assert(digit <= '9');
        digits[i] = digit;
        Wide rest = unit;
        subtract(&rest, &value);
        const int low = compare(&value, &lower), high = compare(&rest, &upper);
        const bool down = low < 0 || (even && !low), up = high < 0 || (even && !high);
        if (down || up) {
            const int near = compare(&value, &rest);
            if (up && (!down || near > 0 || (!near && (digit % 2)))) {
                while (i && digits[i] == '9') {
                    --i;
                }
                if (digits[i] == '9') {
                    digits[i] = '1';
                    ++exponent;
                } else {
                    ++digits[i];
                }
            }
            write_digits(out, (Text){.data = digits, .length = i + 1}, exponent);
            return;
        }
        scale(&value, 10, 0);
        scale(&lower, 10, 0);
        scale(&upper, 10, 0);
    }
    abort();
}
