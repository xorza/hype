//! What `DESIGN.md` names of a float that the operators do not give, from whole numbers: the exact result,
//! rounded once to the nearest float and of two as near to the even one, as IEEE 754 has it and a
//! processor gives. `core` has none of it.

use syntax::FloatType;

/// How the bits of a float type lie: the sign, the exponent, then the fraction.
#[derive(Debug, Clone, Copy)]
struct Format {
    fraction_bits: u32,
    /// The bits of infinity: every bit of the exponent.
    infinity: u64,
    sign: u64,
    /// The exponent of the last bit of the smallest float: that is two to it.
    exponent_min: i32,
}

/// `mantissa * 2^exponent`, below zero where `is_negative`.
#[derive(Debug, Clone, Copy)]
struct Parts {
    is_negative: bool,
    mantissa: u128,
    exponent: i32,
}

/// Which way a float goes to a whole number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rounding {
    Down,
    Up,
    TowardZero,
}

/// The most bits a mantissa has before it is added to: a sum has one more.
const MANTISSA_BITS: u32 = 126;

impl Format {
    const fn new(ty: FloatType) -> Self {
        match ty {
            FloatType::F32 => Self {
                fraction_bits: 23,
                infinity: 0xff << 23,
                sign: 1 << 31,
                exponent_min: -149,
            },
            FloatType::F64 => Self {
                fraction_bits: 52,
                infinity: 0x7ff << 52,
                sign: 1 << 63,
                exponent_min: -1074,
            },
        }
    }

    /// The bits of 1: the middle exponent.
    const fn one(self) -> u64 {
        (self.infinity >> 1) & self.infinity
    }

    const fn magnitude(self, bits: u64) -> u64 {
        bits & (self.sign - 1)
    }

    const fn is_nan(self, bits: u64) -> bool {
        self.magnitude(bits) > self.infinity
    }

    /// The NaN of an operation that has no number to give, as `is_nan` has it.
    const fn nan(self) -> u64 {
        self.infinity | (1 << (self.fraction_bits - 1))
    }

    /// A float that is a number.
    fn parts(self, bits: u64) -> Parts {
        let unit = 1_u64 << self.fraction_bits;
        let magnitude = self.magnitude(bits);
        let fraction = magnitude & (unit - 1);
        let biased = i32::try_from(magnitude >> self.fraction_bits).expect("11 bits at most");
        // The smallest exponent is of a number with no bit before its fraction.
        let (mantissa, above) = match biased {
            0 => (fraction, 0),
            _ => (fraction | unit, biased - 1),
        };
        Parts {
            is_negative: bits & self.sign != 0,
            mantissa: u128::from(mantissa),
            exponent: self.exponent_min + above,
        }
    }

    /// The float nearest a number that is not zero. Where bits were dropped below its lowest, that one
    /// is set, and it has two bits more than a float's at least.
    fn nearest(self, parts: Parts) -> u64 {
        let Parts {
            is_negative,
            mantissa,
            exponent,
        } = parts;
        let sign = if is_negative { self.sign } else { 0 };
        let bits = i32::try_from(mantissa.bit_width()).expect("128 at most");
        let precision = i32::try_from(self.fraction_bits + 1).expect("53 at most");
        let last = (exponent + bits - precision).max(self.exponent_min);
        let drop = last - exponent;
        let kept = if drop <= 0 {
            mantissa << -drop
        } else if let Some(kept) = mantissa.checked_shr(drop.unsigned_abs()) {
            let rest = mantissa & ((1 << drop) - 1);
            let half = 1 << (drop - 1);
            let is_up = rest > half || rest == half && kept & 1 == 1;
            kept + u128::from(is_up)
        } else {
            // Below half of the smallest float.
            0
        };
        // The bit before the fraction adds one to the exponent, and so does rounding up to the
        // next power of two.
        let above = u64::try_from(last - self.exponent_min).expect("not below the smallest");
        let kept = u64::try_from(kept).expect("one more than a mantissa at most");
        let magnitude = (above << self.fraction_bits) + kept;
        sign | magnitude.min(self.infinity)
    }
}

impl Parts {
    /// The same number with `MANTISSA_BITS` bits in its mantissa, which is not zero.
    const fn widened(self) -> Self {
        let by = MANTISSA_BITS - self.mantissa.bit_width();
        Self {
            mantissa: self.mantissa << by,
            exponent: self.exponent - by.cast_signed(),
            ..self
        }
    }
}

/// `a * b + c`, rounded once.
pub(crate) fn mul_add(ty: FloatType, a: u64, b: u64, c: u64) -> u64 {
    let format = Format::new(ty);
    if [a, b, c].iter().any(|&bits| format.is_nan(bits)) {
        return format.nan();
    }
    let sign = (a ^ b) & format.sign;
    let magnitudes = [a, b].map(|bits| format.magnitude(bits));
    if magnitudes.contains(&format.infinity) {
        let is_against = format.magnitude(c) == format.infinity && c & format.sign != sign;
        let is_none = magnitudes.contains(&0) || is_against;
        return if is_none {
            format.nan()
        } else {
            sign | format.infinity
        };
    }
    if format.magnitude(c) == format.infinity {
        return c;
    }
    let (first, second, third) = (format.parts(a), format.parts(b), format.parts(c));
    if magnitudes.contains(&0) {
        // Two zeros of unlike signs are the positive one.
        return match format.magnitude(c) {
            0 => sign & c,
            _ => c,
        };
    }
    let product = Parts {
        is_negative: sign != 0,
        mantissa: first.mantissa * second.mantissa,
        exponent: first.exponent + second.exponent,
    };
    if third.mantissa == 0 {
        return format.nearest(product.widened());
    }
    let (product, third) = (product.widened(), third.widened());
    let (high, low) = if product.exponent >= third.exponent {
        (product, third)
    } else {
        (third, product)
    };
    // What is dropped is told by the lowest bit. A difference that loses more than one bit at its
    // top is of two whose exponents are one apart at most, where nothing is dropped: the low 20 bits
    // of a product, and the more of a float, are zeros.
    let by = (high.exponent - low.exponent).unsigned_abs();
    let moved = low.mantissa.checked_shr(by).unwrap_or(0);
    let is_dropped = low
        .mantissa
        .checked_shr(by)
        .is_none_or(|it| it << by != low.mantissa);
    let moved = moved | u128::from(is_dropped);
    let (is_negative, mantissa) = if high.is_negative == low.is_negative {
        (high.is_negative, high.mantissa + moved)
    } else if high.mantissa >= moved {
        (high.is_negative, high.mantissa - moved)
    } else {
        (low.is_negative, moved - high.mantissa)
    };
    if mantissa == 0 {
        return 0;
    }
    let sum = Parts {
        is_negative,
        mantissa,
        exponent: high.exponent,
    };
    format.nearest(sum)
}

pub(super) fn sqrt(ty: FloatType, bits: u64) -> u64 {
    let format = Format::new(ty);
    // Each zero is its own.
    if format.magnitude(bits) == 0 {
        return bits;
    }
    if format.is_nan(bits) || bits & format.sign != 0 {
        return format.nan();
    }
    if bits == format.infinity {
        return bits;
    }
    let mut parts = format.parts(bits).widened();
    // Half of an exponent is a whole number.
    if parts.exponent % 2 != 0 {
        parts.mantissa <<= 1;
        parts.exponent -= 1;
    }
    let root = parts.mantissa.isqrt();
    let is_more = root * root != parts.mantissa;
    format.nearest(Parts {
        is_negative: false,
        mantissa: (root << 1) | u128::from(is_more),
        exponent: parts.exponent / 2 - 1,
    })
}

/// The whole number next to a float on the side `rounding` says, with its sign, also of a zero.
pub(super) fn round(ty: FloatType, rounding: Rounding, bits: u64) -> u64 {
    let format = Format::new(ty);
    if format.is_nan(bits) {
        return format.nan();
    }
    let sign = bits & format.sign;
    let magnitude = format.magnitude(bits);
    let one = format.one();
    let is_away = match rounding {
        Rounding::Down => sign != 0,
        Rounding::Up => sign == 0,
        Rounding::TowardZero => false,
    };
    if magnitude < one {
        return match magnitude {
            0 => bits,
            _ if is_away => sign | one,
            _ => sign,
        };
    }
    let whole_bits = (magnitude - one) >> format.fraction_bits;
    let Some(fraction_bits) = u64::from(format.fraction_bits).checked_sub(whole_bits) else {
        return bits;
    };
    let unit = 1 << fraction_bits;
    let whole = magnitude & !(unit - 1);
    let is_up = is_away && whole != magnitude;
    // The next power of two has the next exponent.
    sign | (whole + if is_up { unit } else { 0 })
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    /// The floats where something changes: zeros, the smallest and the largest of each kind, whole numbers
    /// and halves, those past which every float is whole, the infinities and a NaN.
    const EDGES: [f64; 24] = [
        0.0,
        -0.0,
        5e-324,
        -5e-324,
        2.225_073_858_507_201e-308,
        f64::MIN_POSITIVE,
        0.499_999_999_999_999_94,
        0.5,
        -0.5,
        0.999_999_999_999_999_9,
        1.0,
        -1.0,
        1.000_000_000_000_000_2,
        1.5,
        2.0,
        -2.5,
        4_503_599_627_370_495.5,
        -4_503_599_627_370_495.5,
        9_007_199_254_740_992.0,
        1e300,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];

    /// Numbers of every kind, each time the same: the bits of xorshift64*.
    fn numbers(count: usize) -> impl Iterator<Item = u64> {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        core::iter::repeat_with(move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_f491_4f6c_dd1d)
        })
        .take(count)
    }

    fn narrow(bits: u64) -> f32 {
        f32::from_bits(bits.try_into().unwrap())
    }

    /// Both give one number, a NaN by any bits.
    fn hold(ty: FloatType, given: u64, expected: f64, of: &[u64]) {
        let (given, expected) = match ty {
            #[expect(clippy::cast_possible_truncation, reason = "it is an `f32`'s value")]
            FloatType::F32 => (
                f64::from(narrow(given)).to_bits(),
                f64::from(expected as f32).to_bits(),
            ),
            FloatType::F64 => (given, expected.to_bits()),
        };
        let is_nan = f64::from_bits(given).is_nan() && f64::from_bits(expected).is_nan();
        assert!(
            is_nan || given == expected,
            "{ty:?} {of:x?}: {given:x} {expected:x}"
        );
    }

    fn hold_one(wide: u64, half: u64) {
        let (f64s, f32s) = (FloatType::F64, FloatType::F32);
        let (value, small) = (f64::from_bits(wide), narrow(half));
        hold(f64s, sqrt(f64s, wide), value.sqrt(), &[wide]);
        hold(f32s, sqrt(f32s, half), small.sqrt().into(), &[half]);
        for (rounding, whole, less) in [
            (Rounding::Down, value.floor(), small.floor()),
            (Rounding::Up, value.ceil(), small.ceil()),
            (Rounding::TowardZero, value.trunc(), small.trunc()),
        ] {
            hold(f64s, round(f64s, rounding, wide), whole, &[wide]);
            hold(f32s, round(f32s, rounding, half), less.into(), &[half]);
        }
    }

    fn hold_three([a, b, c]: [u64; 3], [d, e, f]: [u64; 3]) {
        let ty = FloatType::F64;
        let expected = f64::from_bits(a).mul_add(f64::from_bits(b), f64::from_bits(c));
        hold(ty, mul_add(ty, a, b, c), expected, &[a, b, c]);
        let ty = FloatType::F32;
        let expected = narrow(d).mul_add(narrow(e), narrow(f));
        hold(ty, mul_add(ty, d, e, f), expected.into(), &[d, e, f]);
    }

    /// The standard library's functions are the processor's or a C library's, which are exact too.
    #[test]
    fn whole_numbers_give_what_a_processor_does() {
        // Of an `f32` the edges are its own: the same fractions and exponents, cut to its bits.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "an edge of `f32` is near one of `f64`"
        )]
        let halves = EDGES.map(|edge| u64::from((edge as f32).to_bits()));
        let wide = EDGES.map(f64::to_bits);
        for (a, d) in wide.into_iter().zip(halves) {
            hold_one(a, d);
            for (b, e) in wide.into_iter().zip(halves) {
                for (c, f) in wide.into_iter().zip(halves) {
                    hold_three([a, b, c], [d, e, f]);
                }
            }
        }
        let half = |bits: u64| bits >> 32;
        let all: Vec<u64> = numbers(60_000).collect();
        for of in all.as_chunks::<3>().0 {
            hold_one(of[0], half(of[0]));
            hold_three(*of, of.map(half));
            // Near each other, so that a sum loses its top bits: a third number close to minus the
            // product.
            let [a, b, near] = of.map(|bits| (bits >> 2) | 0x3000_0000_0000_0000);
            let product = -(f64::from_bits(a) * f64::from_bits(b));
            let c = product.to_bits() ^ (near & 7);
            let [d, e] = [a, b].map(|bits| ((bits >> 32) & 0x3fff_ffff) | 0x3000_0000);
            let product = -(narrow(d) * narrow(e));
            let f = u64::from(product.to_bits()) ^ (near & 7);
            hold_three([a, b, c], [d, e, f]);
        }
    }

    #[test]
    fn a_product_and_a_sum_are_rounded_once() {
        let ty = FloatType::F64;
        let of = |a: f64, b: f64, c: f64| {
            f64::from_bits(mul_add(ty, a.to_bits(), b.to_bits(), c.to_bits()))
        };
        // (1 + 2^-52)^2 is 1 + 2^-51 + 2^-104, whose last part two roundings lose.
        let a = 1.0 + f64::EPSILON;
        let c = -(1.0 + 2.0 * f64::EPSILON);
        assert_eq!(of(a, a, c).to_bits(), 2.0_f64.powi(-104).to_bits());
        assert_eq!((a * a + c).to_bits(), 0);
        // 2 * 3 + 4
        assert_eq!(of(2.0, 3.0, 4.0).to_bits(), 10.0_f64.to_bits());
    }
}
