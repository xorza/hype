/// One case that holds several files, as a package of modules: a line `//- name` starts the
/// file of that name, which runs to the next such line. As rust-analyzer's test fixtures
/// mark their files with `//- /path`.
#[derive(Debug, PartialEq, Eq)]
pub struct Fixture<'t> {
    files: Vec<(&'t str, &'t str)>,
}

impl<'t> Fixture<'t> {
    const MARK: &'static str = "//- ";

    /// Splits a case into its files. What stands before the first mark is the file named
    /// `first`, left out where it is blank; a file's lines count from the one after its mark.
    pub fn parse(text: &'t str, first: &'t str) -> Self {
        let mut files = Vec::new();
        let mut name = first;
        let mut start = 0;
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            if let Some(next) = line.strip_prefix(Self::MARK) {
                files.push((name, &text[start..at]));
                name = next.trim_end();
                start = at + line.len();
            }
            at += line.len();
        }
        files.push((name, &text[start..]));
        if files[0].1.trim().is_empty() && files.len() > 1 {
            files.remove(0);
        }
        Self { files }
    }

    /// Each file's name and text, in the order written.
    pub fn files(&self) -> &[(&'t str, &'t str)] {
        &self.files
    }
}
