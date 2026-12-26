/// One case that holds several files, as a package of modules: a line `//- name` starts the
/// file of that name, which runs to the next such line. As rust-analyzer's test fixtures
/// mark their files with `//- /path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixture<'t> {
    case: &'t str,
    files: Vec<(&'t str, &'t str)>,
    /// Whether a mark starts the first file, too.
    is_marked: bool,
}

/// One package of a case.
#[derive(Debug, PartialEq, Eq)]
pub struct FixturePackage<'t> {
    /// The folder beside the package being built, whose own is empty.
    pub folder: &'t str,
    /// The text of its manifest: where the case holds none, one that names the package alone.
    pub manifest: String,
    /// The text of the `workspace.hype` in its folder.
    pub workspace: Option<&'t str>,
    pub modules: Vec<FixtureModule<'t>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FixtureModule<'t> {
    /// As the mark writes it: `world.map`.
    pub path: &'t str,
    pub text: &'t str,
}

impl<'t> Fixture<'t> {
    const MARK: &'static str = "//- ";
    const MANIFEST: &'static str = "package";
    const WORKSPACE: &'static str = "workspace";

    /// Splits the text of the case named `case` into its files. What stands before the first
    /// mark is `main`, left out where it is blank; a file's lines count from the one after its
    /// mark.
    pub fn parse(case: &'t str, text: &'t str) -> Self {
        let mut files = Vec::new();
        let mut name = "main";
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
        let is_marked = files[0].1.trim().is_empty() && files.len() > 1;
        if is_marked {
            files.remove(0);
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

    /// Each file's name and text, in the order written.
    pub fn files(&self) -> &[(&'t str, &'t str)] {
        &self.files
    }

    /// The case's text with each file, by its name and its text, as `rewrite` gives it.
    pub fn rewritten(&self, rewrite: impl Fn(&str, &str) -> String) -> String {
        let mut case = String::new();
        for (nth, &(name, text)) in self.files.iter().enumerate() {
            if nth > 0 || self.is_marked {
                case.extend([Self::MARK, name, "\n"]);
            }
            case.push_str(&rewrite(name, text));
        }
        case
    }

    /// Whether the file `name` is a manifest, a package's or a workspace's.
    pub fn is_manifest(name: &str) -> bool {
        let file = name.rsplit('/').next();
        file == Some(Self::MANIFEST) || file == Some(Self::WORKSPACE)
    }

    /// The case with `text` as its `nth` file.
    #[must_use]
    pub fn with_text(&self, nth: usize, text: &'t str) -> Self {
        let mut changed = self.clone();
        changed.files[nth].1 = text;
        changed
    }

    /// The files as another case, named `case`.
    #[must_use]
    pub fn renamed(&self, case: &'t str) -> Self {
        Self {
            case,
            ..self.clone()
        }
    }

    /// The packages the files are of: the one being built, then each dependency in the order
    /// its folder is first named. The file `package` is a manifest, `workspace` that of a
    /// workspace in the folder, and any other the module of that path; one named `folder/…` is of the package in that folder. A package without
    /// a manifest is named `corpus.` and the case, or its folder.
    pub fn packages(&self) -> Vec<FixturePackage<'t>> {
        let mut packages = vec![FixturePackage::named("", self.case)];
        for &(name, text) in &self.files {
            let (folder, path) = name.split_once('/').unwrap_or(("", name));
            let at = packages.iter().position(|package| package.folder == folder);
            let at = at.unwrap_or_else(|| {
                packages.push(FixturePackage::named(folder, folder));
                packages.len() - 1
            });
            match path {
                Self::MANIFEST => packages[at].manifest = String::from(text),
                Self::WORKSPACE => packages[at].workspace = Some(text),
                _ => packages[at].modules.push(FixtureModule { path, text }),
            }
        }
        packages
    }
}

impl<'t> FixturePackage<'t> {
    fn named(folder: &'t str, name: &str) -> Self {
        Self {
            folder,
            manifest: format!("name = \"corpus.{name}\"\n"),
            workspace: None,
            modules: Vec::new(),
        }
    }

    /// Where the `workspace.hype` lies, from the folder of the package being built.
    pub fn workspace_path(&self) -> String {
        self.path("workspace.hype")
    }

    /// Where the manifest lies, from the folder of the package being built.
    pub fn manifest_path(&self) -> String {
        self.path("package.hype")
    }

    /// Where a module's file lies, from the folder of the package being built.
    pub fn module_path(&self, module: &FixtureModule<'_>) -> String {
        self.path(&format!("src/{}.hype", module.path.replace('.', "/")))
    }

    fn path(&self, file: &str) -> String {
        if self.folder.is_empty() {
            String::from(file)
        } else {
            format!("{}/{file}", self.folder)
        }
    }
}
