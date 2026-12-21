//! The parser against its corpora: `syntax/` holds source files and `manifest/` manifests. A
//! case that parses expects its tree in a `.ast` file; one that does not expects, in a `.err`
//! file, its errors as they print and then the tree the parser recovered.

use std::path::Path;

use hyperion_collections::Table;
use hyperion_corpus::{Corpus, Mode, Outcome};
use hyperion_source::SourceFile;
use hyperion_syntax::Ast;

fn outcome(name: &str, text: &str, ast: &Ast) -> Outcome {
    let mut tree = String::new();
    ast.dump(text, &mut tree);
    if ast.errors().is_empty() {
        return Outcome {
            extension: "ast",
            text: tree,
        };
    }

    let mut files = Table::new();
    let file = files.push(SourceFile::new(name.to_owned(), text.to_owned()).unwrap());
    let mut errors = ast.errors().to_vec();
    errors.sort_by_key(|error| (error.at.start(), error.at.end()));
    let mut text = String::new();
    for error in errors {
        error.diagnostic(file).render(&files, &mut text);
    }
    text.push('\n');
    text.push_str(&tree);
    Outcome {
        extension: "err",
        text,
    }
}

const fn corpus(folder: &Path) -> Corpus<'_> {
    Corpus {
        folder,
        case_extension: "hype",
        expectation_extensions: &["ast", "err"],
    }
}

#[test]
fn syntax() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/syntax");
    corpus(&folder).check(Mode::from_env(), |name, text| {
        outcome(name, text, &Ast::parse(text))
    });
}

#[test]
fn manifest() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/manifest");
    corpus(&folder).check(Mode::from_env(), |name, text| {
        outcome(name, text, &Ast::parse_manifest(text))
    });
}
