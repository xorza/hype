use std::collections::HashSet;

use crate::repository::{is_asset_path, is_hon_path};

/// One case that holds several files: a line `//- path` starts the file at that path, which runs to the next such line. As
/// rust-analyzer's test fixtures mark their files with `//- /path`, and Go's `txtar` with `-- path --`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixture<'t> {
    case: &'t str,
    files: Vec<(&'t str, &'t str)>,
    is_marked: bool,
}

impl<'t> Fixture<'t> {
    /// What a line starts with that starts a file.
    pub const MARK: &'static str = "//- ";

    /// Splits the text of the case named `case` into its files. A file's lines count from the one after its mark. A text that does not
    /// start with a mark is one file, at the path `case`.
    pub fn parse(case: &'t str, text: &'t str) -> Self {
        let is_marked = text.starts_with(Self::MARK);
        let mut files = Vec::new();
        let mut path = case;
        let mut start = 0;
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            if let Some(next) = line.strip_prefix(Self::MARK) {
                assert!(is_marked, "{case}: a text stands before the first mark");
                if at > 0 {
                    files.push((path, &text[start..at]));
                }
                path = next.trim_end();
                start = at + line.len();
            }
            at += line.len();
        }
        files.push((path, &text[start..]));
        let mut paths = HashSet::new();
        for (path, _) in &files {
            assert!(paths.insert(path), "{case}: two files are at {path}");
        }
        Self {
            case,
            files,
            is_marked,
        }
    }

    /// The name of the case.
    pub const fn case(&self) -> &'t str {
        self.case
    }

    /// Each file's path and text, in the order written.
    pub fn files(&self) -> &[(&'t str, &'t str)] {
        &self.files
    }

    /// The path and the text of each file that is Hype, or in the format of its values, by its place among all: a package's `assets/`
    /// may hold what no compiler reads.
    pub fn sources(&self) -> impl Iterator<Item = (usize, (&'t str, &'t str))> {
        let files = self.files.iter().copied().enumerate();
        files.filter(|(_, (path, _))| !is_asset_path(path))
    }

    /// The sources that a test changes, by their places: all but a manifest that gives a name alone, as there is little to learn of
    /// changes to that.
    pub fn changeable(&self) -> Vec<usize> {
        let is_name_alone = |path: &str, text: &str| {
            is_hon_path(path) && text.starts_with("Package(name: \"") && text.lines().count() == 1
        };
        self.sources()
            .filter(|(_, (path, text))| !is_name_alone(path, text))
            .map(|(nth, _)| nth)
            .collect()
    }

    /// The case's text with each source, by its path and its text, as `rewrite` gives it.
    pub fn rewritten(&self, rewrite: impl Fn(&str, &str) -> String) -> String {
        let mut case = String::new();
        for &(path, text) in &self.files {
            if self.is_marked {
                case.extend([Self::MARK, path, "\n"]);
            }
            if is_asset_path(path) {
                case.push_str(text);
            } else {
                case.push_str(&rewrite(path, text));
            }
        }
        case
    }

    /// The case with `text` as its `nth` file.
    #[must_use]
    pub fn with_text(&self, nth: usize, text: &'t str) -> Self {
        let mut changed = self.clone();
        changed.files[nth].1 = text;
        changed
    }
}
