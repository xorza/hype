use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use hype_collections::Table;
use hype_source::SourceFile;
use hype_syntax::Ast;

use crate::error::LoadError;
use crate::package_files::{self, io_at};
use crate::{asked, print};

/// What `hype fmt` does with a file that is not in the one style. Either way it is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FmtMode {
    Write,
    Check,
}

/// What a text is parsed as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileKind {
    Module,
    Manifest,
}

impl FileKind {
    fn parse(self, text: &str) -> Ast {
        match self {
            Self::Module => Ast::parse(text),
            Self::Manifest => Ast::parse_manifest(text),
        }
    }
}

/// Formats the files of the packages of `folder`, and gives whether all is well: no file has an
/// error, and none is to be changed that is not. A file with an error stays as it is, and the
/// others are formatted. Every file is read before one is written.
pub(crate) fn format_packages(folder: &Path, mode: FmtMode) -> Result<bool, LoadError> {
    let mut files = Vec::new();
    let packages = asked::packages(folder)?;
    let workspace = package_files::workspace(folder);
    if package_files::exists(&workspace)? {
        files.push((FileKind::Manifest, package_files::read(workspace)?));
    }
    for package in packages {
        let package = package.strip_prefix(".").unwrap_or(&package);
        let manifest = package_files::read(package_files::manifest(package))?;
        files.push((FileKind::Manifest, manifest));
        for module in package_files::modules(package)? {
            files.push((FileKind::Module, package_files::read(module.path)?));
        }
    }

    let mut report = String::new();
    let mut changed = Vec::new();
    for (kind, file) in files {
        let ast = kind.parse(file.text());
        if !ast.errors().is_empty() {
            push_errors(&ast, file, &mut report);
            continue;
        }
        let formatted = hype_fmt::format(&ast, file.text());
        if formatted != file.text() {
            changed.push((PathBuf::from(file.name()), formatted));
        }
    }
    let is_parsed = report.is_empty();
    print(io::stderr(), &report);

    let mut names = String::new();
    let mut failed = None;
    for (path, formatted) in &changed {
        if mode == FmtMode::Write
            && let Err(error) = io_at(path, fs::write(path, formatted))
        {
            failed = Some(error);
            break;
        }
        names.push_str(path.to_str().expect("a source file's name is UTF-8"));
        names.push('\n');
    }
    print(io::stdout(), &names);
    if let Some(error) = failed {
        return Err(error);
    }
    if mode == FmtMode::Write || changed.is_empty() {
        return Ok(is_parsed);
    }
    let count = changed.len();
    let files = if count == 1 { "file is" } else { "files are" };
    print(io::stderr(), &format!("{count} {files} not formatted\n"));
    Ok(false)
}

/// Formats the text of `input` to `output`, and gives whether it has no error: those it has go
/// to `errors`, and it to nowhere.
///
/// A manifest is told from a module by what it says: no text is both, but one of comments
/// alone, which is formatted the same as either.
pub(crate) fn format_stream(
    input: &mut impl io::Read,
    output: &mut impl Write,
    errors: &mut impl Write,
) -> Result<bool, LoadError> {
    let path = PathBuf::from("<stdin>");
    let mut bytes = Vec::new();
    io_at(&path, input.read_to_end(&mut bytes))?;
    let file = package_files::source(path.clone(), bytes)?;
    let asts = [FileKind::Module, FileKind::Manifest].map(|kind| kind.parse(file.text()));
    if let Some(ast) = asts.iter().find(|ast| ast.errors().is_empty()) {
        let formatted = hype_fmt::format(ast, file.text());
        io_at(&path, output.write_all(formatted.as_bytes()))?;
        return Ok(true);
    }
    let [module, manifest] = &asts;
    // The one it is nearer to is what it was meant as.
    let ast = if manifest.errors().len() < module.errors().len() {
        manifest
    } else {
        module
    };
    let mut report = String::new();
    push_errors(ast, file, &mut report);
    print(errors, &report);
    Ok(false)
}

/// Appends the errors of `file`, whose tree is `ast`, as they print, in the order of the text.
fn push_errors(ast: &Ast, file: SourceFile, report: &mut String) {
    let mut errors = ast.errors().to_vec();
    errors.sort_by_key(|error| (error.at.start(), error.at.end()));
    let mut files = Table::new();
    let id = files.push(file);
    for error in errors {
        error.diagnostic(id).render(&files, report);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_formatted_as_what_it_is() {
        let format = |text: &str| {
            let (mut out, mut errors) = (Vec::new(), Vec::new());
            let is_parsed = format_stream(&mut text.as_bytes(), &mut out, &mut errors).unwrap();
            let [out, errors] = [out, errors].map(|text| String::from_utf8(text).unwrap());
            assert_eq!(is_parsed, errors.is_empty());
            if is_parsed { Ok(out) } else { Err(errors) }
        };
        let formatted = |text: &str| Ok(String::from(text));
        assert_eq!(format("fn  f(){}"), formatted("fn f() { }\n"));
        assert_eq!(
            format("name=\"mona.pong\""),
            formatted("name = \"mona.pong\"\n")
        );
        assert_eq!(format("  // a"), formatted("// a\n"));
        assert_eq!(format(""), formatted(""));
        // The errors are those of what it is nearer to: as a manifest, `fn` is a key.
        let wrong = "<stdin>:1:7: error: expected a name, found `{`\nfn f( { }\n      ^\n";
        assert_eq!(format("fn f( { }"), Err(String::from(wrong)));

        let not_utf_8 = format_stream(&mut &[0xff_u8][..], &mut Vec::new(), &mut Vec::new());
        assert!(
            matches!(not_utf_8, Err(LoadError::NotUtf8 { path }) if path == Path::new("<stdin>"))
        );
    }
}
