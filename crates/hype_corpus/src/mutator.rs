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

    /// xorshift64*.
    const fn next(&mut self) -> u64 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        self.state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number under `bound`, which is not zero.
    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).unwrap()).unwrap()
    }

    /// A place in `text` between two characters, its ends included.
    fn boundary(&mut self, text: &str) -> usize {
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

    /// Puts a word of `text` in place of another, a name, a keyword or a number: most such texts
    /// parse, and mean something else. A text of no word stays.
    pub fn replace_word(&mut self, text: &mut String) {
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
}
