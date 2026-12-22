use alloc::format;
use alloc::string::String;
use core::fmt::Write as _;

/// More digits than a float takes to be written exactly.
const EXACT_DIGITS: usize = 1100;

/// A float as `std`'s `Show` writes it: the fewest digits that read back as it, of two as near the
/// one whose last digit is even, with an exponent below `1e-5` and from `1e16` on. So a value has
/// one text, in an instance's name too, whichever of the compilers wrote it. Rust's `Debug` has
/// another bound and takes the digit above of two as near.
pub(crate) fn of_f64(value: f64) -> String {
    written(&format!("{value:e}"), value, |text| {
        text.parse() == Ok(value)
    })
}

/// [`of_f64`] of an `f32`, which fewer digits read back as.
pub(crate) fn of_f32(value: f32) -> String {
    written(&format!("{value:e}"), f64::from(value), |text| {
        text.parse() == Ok(value)
    })
}

/// `shortest` is the fewest digits with an exponent, of `value`, and `is_read` whether a text
/// reads back as it.
fn written(shortest: &str, value: f64, is_read: impl Fn(&str) -> bool) -> String {
    if !value.is_finite() {
        return format!("{value:?}");
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let (mut digits, exponent) = split(shortest);
    let places = i32::try_from(digits.len() - 1).expect("a float has 17 digits at most");
    let last = digits.pop().expect("a number has a digit");
    digits.push(match last {
        '1' | '3' | '5' | '7' | '9' => {
            let below = char::from_u32(u32::from(last) - 1).expect("the digit before an odd one");
            let lower = format!("{digits}{below}");
            let (exact, _) = split(&format!("{value:.EXACT_DIGITS$e}"));
            // Halfway to the digit below, the rest of what it is exactly is a 5.
            let is_tie = exact.trim_end_matches('0').strip_prefix(&*lower) == Some("5");
            if is_tie && is_read(&format!("{sign}{lower}e{}", exponent - places)) {
                below
            } else {
                last
            }
        }
        _ => last,
    });
    let mut text = String::from(sign);
    let size = usize::try_from(exponent.unsigned_abs()).expect("an exponent is under 400");
    if !(-5..16).contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        write!(text, "{first}{point}{rest}e{exponent}").expect("a `String` takes every write");
    } else if exponent < 0 {
        text.push_str("0.");
        text.extend((1..size).map(|_| '0'));
        text.push_str(&digits);
    } else {
        let (whole, rest) = digits.split_at(digits.len().min(size + 1));
        text.push_str(whole);
        text.extend((whole.len()..=size).map(|_| '0'));
        text.push('.');
        text.push_str(if rest.is_empty() { "0" } else { rest });
    }
    text
}

/// The digits of a number that `{:e}` wrote, and the power of ten of the first.
fn split(text: &str) -> (String, i32) {
    let (mantissa, exponent) = text.split_once('e').expect("the format writes an exponent");
    let digits = mantissa.chars().filter(char::is_ascii_digit).collect();
    (digits, exponent.parse().expect("an exponent is a number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_float_is_written_as_the_library_writes_it() {
        for (value, written) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (0.5, "0.5"),
            (-0.0025, "-0.0025"),
            (100.0, "100.0"),
            (123_456.789, "123456.789"),
            // Each side of the two bounds of an exponent.
            (1e-5, "0.00001"),
            (9.5e-6, "9.5e-6"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e16"),
            (1.5e300, "1.5e300"),
            (5e-324, "5e-324"),
            // Exactly `….25`, as near to `….2` as to `….3`.
            (7_167_081_180_460_093.0 / 4.0, "1791770295115023.2"),
            (-7_167_081_180_460_093.0 / 4.0, "-1791770295115023.2"),
            // Exactly `….75`, whose `8` is even.
            (7_167_081_180_460_095.0 / 4.0, "1791770295115023.8"),
        ] {
            assert_eq!(of_f64(value), written);
        }
        assert_eq!(of_f64(f64::NEG_INFINITY), "-inf");
        assert_eq!(of_f64(f64::NAN), "NaN");
        // Each width has its own fewest digits.
        assert_eq!(of_f32(0.1), "0.1");
        assert_eq!(of_f64(f64::from(0.1_f32)), "0.10000000149011612");
    }
}
