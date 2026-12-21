mod table;

use core::cmp::Ordering;

use crate::width::table::RANGES;

/// The cells a character takes in a row of a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Width {
    /// A character drawn over the one before it or not at all: a combining mark, a joiner.
    Zero,
    One,
    /// An East Asian wide or fullwidth character, most emoji among them.
    Two,
}

impl Width {
    /// By the rules of Markus Kuhn's [`wcwidth`](https://www.cl.cam.ac.uk/~mgk25/ucs/wcwidth.c),
    /// which the C libraries' `wcwidth` and so the terminals descend from, over the Unicode
    /// version `table.rs` names. The first that holds: U+00AD is one cell; a nonspacing or
    /// enclosing mark, a format character and a Hangul vowel or trailing consonant are none; an
    /// East Asian wide or fullwidth character is two; every other is one.
    ///
    /// A character is measured alone. A terminal that draws a sequence as one picture, as emoji
    /// joined by U+200D, gives it fewer cells than its parts have here, and terminals differ in
    /// which they draw so. Refused: the rules of the `unicode-width` crate, which measure such
    /// sequences as the terminals that join them do and are wrong on the others.
    ///
    /// A control character has no width, as a terminal acts on it: it is not asked about.
    pub(crate) fn of(c: char) -> Self {
        debug_assert!(!c.is_control());
        let found = RANGES.binary_search_by(|&(first, last, _)| {
            if last < c {
                Ordering::Less
            } else if first > c {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        });
        match found {
            Ok(at) => RANGES[at].2,
            Err(_) => Self::One,
        }
    }

    pub(crate) const fn cells(self) -> usize {
        match self {
            Self::Zero => 0,
            Self::One => 1,
            Self::Two => 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_width_is_the_first_rule_that_holds() {
        let cases = [
            ('a', Width::One),
            ('~', Width::One),
            // The soft hyphen, a format character the rules name as one cell.
            ('\u{ad}', Width::One),
            // Each side of the first run of combining marks, U+0300 to U+036F.
            ('\u{2ff}', Width::One),
            ('\u{300}', Width::Zero),
            ('\u{36f}', Width::Zero),
            ('\u{370}', Width::One),
            // Hangul: a leading consonant is wide, a vowel and a trailing consonant none.
            ('\u{10ff}', Width::One),
            ('\u{1100}', Width::Two),
            ('\u{115f}', Width::Two),
            ('\u{1160}', Width::Zero),
            ('\u{11ff}', Width::Zero),
            ('\u{1200}', Width::One),
            ('\u{d7b0}', Width::Zero),
            // Format characters: the zero width space, the joiner, the byte order mark.
            ('\u{200b}', Width::Zero),
            ('\u{200d}', Width::Zero),
            ('\u{2010}', Width::One),
            ('\u{feff}', Width::Zero),
            // The ideographic space is fullwidth, `日` wide.
            ('\u{3000}', Width::Two),
            ('日', Width::Two),
            // A mark that is East Asian wide too: no cell, by the earlier rule.
            ('\u{3099}', Width::Zero),
            // Fullwidth `！` to `｠`, then the halfwidth forms.
            ('\u{ff01}', Width::Two),
            ('\u{ff60}', Width::Two),
            ('\u{ff61}', Width::One),
            ('😀', Width::Two),
            // Code points of planes 2 and 3 are wide, assigned or not, up to U+2FFFD.
            ('\u{2fffd}', Width::Two),
            ('\u{2fffe}', Width::One),
            // The last variation selector, a mark.
            ('\u{e01ef}', Width::Zero),
            ('\u{e01f0}', Width::One),
            ('\u{10ffff}', Width::One),
        ];
        for (c, width) in cases {
            assert_eq!(Width::of(c), width, "U+{:04X}", u32::from(c));
        }
        assert_eq!(Width::Zero.cells(), 0);
        assert_eq!(Width::One.cells(), 1);
        assert_eq!(Width::Two.cells(), 2);
    }

    #[test]
    fn the_table_is_in_order_and_holds_no_run_twice() {
        for &(first, last, width) in RANGES {
            assert!(first <= last, "U+{:04X}", u32::from(first));
            assert_ne!(width, Width::One, "U+{:04X}", u32::from(first));
        }
        for pair in RANGES.windows(2) {
            let ((_, last, width), (first, _, next)) = (pair[0], pair[1]);
            assert!(last < first, "U+{:04X}", u32::from(first));
            // Two runs of one width that touch are one run. U+D7FF is before the surrogates.
            let touch = u32::from(last) + 1 == u32::from(first);
            assert!(!(touch && width == next), "U+{:04X}", u32::from(first));
        }
        // No ASCII character is in it: the common line is cells by its length.
        assert_eq!(RANGES[0].0, '\u{300}');
    }
}
