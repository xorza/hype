use core::ops::Range;

/// A fixed sequence of changes to a text that look random: what a test feeds a stage that must
/// take any text. The same seed gives the same sequence on every machine, so a failure comes
/// back.
#[derive(Debug)]
pub struct Mutator {
    state: u64,
}

impl Mutator {
    /// What a mutation may put into a text: brackets and quotes left open, the marks statements
    /// and items turn on, keywords, a literal and a character outside ASCII.
    const PIECES: [&str; 28] = [
        "{", "}", "(", ")", "[", "]", "\"", "'", "\n", " ", ",", ".", ":", "=", "=>", "|", "@",
        "?", "..", "fn", "if", "else", "comptime", "let", "x", "1_u8", "\\", "é",
    ];

    /// `seed` is not zero: the sequence of zero is all zeros.
    pub const fn new(seed: u64) -> Self {
        assert!(seed != 0);
        Self { state: seed }
    }

    /// The sequence of the test case `name`, the same whatever other cases there are.
    pub fn of(name: &str) -> Self {
        Self::new(Self::seed_of(name))
    }

    /// FNV-1a.
    pub fn seed_of(name: &str) -> u64 {
        name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// xorshift64*.
    const fn next(&mut self) -> u64 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        self.state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number under `bound`, which is not zero.
    pub fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).unwrap()).unwrap()
    }

    /// A place in `text` between two characters, its ends included.
    pub fn boundary(&mut self, text: &str) -> usize {
        let mut at = self.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    /// Changes `text` once: a piece cut out, doubled, moved, everything after a place dropped,
    /// or one of the fixed pieces put in.
    pub fn mutate(&mut self, text: &mut String) {
        let (a, b) = (self.boundary(text), self.boundary(text));
        let (start, end) = (a.min(b), a.max(b));
        match self.below(5) {
            0 => text.replace_range(start..end, ""),
            1 => {
                let piece = String::from(&text[start..end]);
                text.insert_str(end, &piece);
            }
            2 => {
                let piece = String::from(&text[start..end]);
                text.replace_range(start..end, "");
                let at = self.boundary(text);
                text.insert_str(at, &piece);
            }
            3 => text.truncate(start),
            _ => text.insert_str(start, Self::PIECES[self.below(Self::PIECES.len())]),
        }
    }

    /// Changes `text` as one who writes it does: a line taken away, doubled or put in the place of
    /// another, a name given away, a `return` on a line of its own, or a type that is not declared or
    /// has no value. Most such texts parse. One with no place for the change stays.
    pub fn edit_line(&mut self, text: &mut String) {
        let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
        if lines.is_empty() {
            return;
        }
        let kind = self.below(6);
        let (a, b) = (self.below(lines.len()), self.below(lines.len()));
        match kind {
            0 => {
                lines.remove(a);
            }
            1 => lines.insert(a, lines[a]),
            2 => lines.swap(a, b),
            3 => lines.insert(a, "return\n"),
            4 => {
                let is_name = |word: &str| word.starts_with(|c: char| c.is_ascii_lowercase());
                return self.edit_word(text, is_name, |text, word| {
                    text.insert_str(word.end, ".move()");
                });
            }
            _ => {
                let ty = ["Never", "Missing"][self.below(2)];
                let is_type = |word: &str| {
                    word.starts_with(|c: char| c.is_ascii_uppercase())
                        || matches!(word, "i32" | "u8" | "i64" | "usize" | "bool")
                };
                return self.edit_word(text, is_type, |text, word| text.replace_range(word, ty));
            }
        }
        *text = lines.concat();
    }

    /// Changes `text` by `edit` at one of the words that `is_meant` takes, if it has any.
    fn edit_word(
        &mut self,
        text: &mut String,
        is_meant: impl Fn(&str) -> bool,
        edit: impl Fn(&mut String, Range<usize>),
    ) {
        let mut words = Self::words(text);
        words.retain(|word| is_meant(&text[word.clone()]));
        if !words.is_empty() {
            let word = words.swap_remove(self.below(words.len()));
            edit(text, word);
        }
    }

    /// Where each word of `text` is: a name, a keyword or a number.
    pub fn words(text: &str) -> Vec<Range<usize>> {
        let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let mut words = Vec::new();
        let mut start = None;
        for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
            match start {
                None if is_part(c) => start = Some(at),
                Some(from) if !is_part(c) => {
                    words.push(from..at);
                    start = None;
                }
                _ => {}
            }
        }
        words
    }

    /// Puts a word of `text` in place of another: most such texts parse, and mean something else. A
    /// text of no word stays.
    pub fn replace_word(&mut self, text: &mut String) {
        let words = Self::words(text);
        if words.is_empty() {
            return;
        }
        let replaced = words[self.below(words.len())].clone();
        let word = String::from(&text[words[self.below(words.len())].clone()]);
        text.replace_range(replaced, &word);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_takes_the_place_of_another() {
        let mut mutator = Mutator::new(1);
        let mut seen = Vec::new();
        for _ in 0..64 {
            let mut text = String::from("a(b_1é)");
            mutator.replace_word(&mut text);
            seen.push(text);
        }
        seen.sort_unstable();
        seen.dedup();
        // Each of the two words by each, itself among them.
        assert_eq!(seen, ["a(aé)", "a(b_1é)", "b_1(b_1é)"]);
        let mut text = String::from("(é)");
        mutator.replace_word(&mut text);
        assert_eq!(text, "(é)");
    }

    #[test]
    fn a_line_is_edited_in_each_way() {
        let mut mutator = Mutator::new(1);
        let mut seen = Vec::new();
        for _ in 0..512 {
            let mut text = String::from("a(B)\n2\n");
            mutator.edit_line(&mut text);
            seen.push(text);
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(
            seen,
            [
                "2\n",
                "2\na(B)\n",
                "a(B)\n",
                "a(B)\n2\n",
                "a(B)\n2\n2\n",
                "a(B)\na(B)\n2\n",
                "a(B)\nreturn\n2\n",
                "a(Missing)\n2\n",
                "a(Never)\n2\n",
                "a.move()(B)\n2\n",
                "return\na(B)\n2\n",
            ]
        );
        for untouched in ["", "2"] {
            let mut text = String::from(untouched);
            for _ in 0..8 {
                mutator.edit_word(&mut text, |word| word == "a", |text, _| text.clear());
            }
            assert_eq!(text, untouched);
        }
        let mut text = String::new();
        mutator.edit_line(&mut text);
        assert_eq!(text, "");
    }
}
