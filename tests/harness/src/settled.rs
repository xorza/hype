use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;

use crate::sha256::{DIGEST_LEN, digest};

/// A hash of all that an answer hangs on.
pub type Question = [u8; DIGEST_LEN];

/// What was asked before and was right, kept from run to run as a hash alone, so that a test does not ask it again.
#[derive(Debug)]
pub struct Settled {
    before: HashSet<Question>,
    /// `None` where nothing is kept.
    file: Option<Mutex<File>>,
    /// What this run asks of the cases of a folder.
    begun: Mutex<HashSet<Question>>,
}

impl Settled {
    /// How many are kept: some of each of the last builds, at 32 bytes each.
    const COUNT_MAX: usize = 1 << 17;

    /// Everything is asked.
    pub fn nothing() -> Self {
        Self {
            before: HashSet::new(),
            file: None,
            begun: Mutex::default(),
        }
    }

    /// What earlier runs left at `path`, and this one adds to. With too many of them it starts anew.
    pub fn open(path: &Path) -> Self {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bytes = fs::read(path).unwrap_or_default();
        // A run that was ended as it wrote leaves a part of one behind.
        let (whole, rest) = bytes.as_chunks::<DIGEST_LEN>();
        let goes_on = rest.is_empty() && whole.len() < Self::COUNT_MAX;
        let mut options = File::options();
        options.create(true);
        let file = if goes_on {
            options.append(true).open(path).unwrap()
        } else {
            options.write(true).truncate(true).open(path).unwrap()
        };
        Self {
            before: if goes_on {
                whole.iter().copied().collect()
            } else {
                HashSet::new()
            },
            file: Some(Mutex::new(file)),
            begun: Mutex::default(),
        }
    }

    /// What is asked, of all the parts that the answer hangs on.
    pub fn question(parts: &[&[u8]]) -> Question {
        let mut all = Vec::new();
        for part in parts {
            // So that no two lists of parts run together.
            all.extend(part.len().to_le_bytes());
            all.extend(*part);
        }
        digest(&all)
    }

    /// Whether an earlier run found it right.
    pub fn has(&self, question: &Question) -> bool {
        self.before.contains(question)
    }

    /// Says that a check asks `asked` of each case of a folder. Two that ask the same would each take for right what the other found.
    pub(crate) fn begin(&self, asked: Question) {
        if self.file.is_some() {
            let is_new = self.begun.lock().unwrap().insert(asked);
            assert!(is_new, "two checks of these cases ask by one question");
        }
    }

    /// Keeps that it is right.
    pub fn add(&self, question: &Question) {
        if let Some(file) = &self.file {
            file.lock().unwrap().write_all(question).unwrap();
        }
    }
}

/// What is settled of the cases that one test asks about.
#[derive(Debug, Clone, Copy)]
pub struct SettledCases<'s> {
    pub settled: &'s Settled,
    /// What is asked of each, and all that every answer hangs on.
    pub asked: Question,
}

/// The line that says what of a test was not asked again, as it was right before. `None` where all was asked.
pub fn left_out(what: &str, settled_count: usize, count: usize) -> Option<String> {
    let which = if count == 1 {
        String::from("was")
    } else {
        format!("{settled_count} of {count} were")
    };
    (settled_count > 0).then(|| format!("{what}: {which} right before, HYPE_RERUN=1 asks again\n"))
}
