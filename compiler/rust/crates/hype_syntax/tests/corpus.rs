//! The parser against its suites: `syntax/` holds source files and `manifest/` manifests. A
//! case that parses expects its tree in a `.ast` file; one that does not expects, in a `.err`
//! file, its errors as they print and then the tree the parser recovered.

use hype_collections::Table;
use hype_corpus::{Mode, Outcome, Suite};
use hype_source::SourceFile;
use hype_syntax::Ast;

fn outcome(name: &str, text: &str, ast: &Ast) -> Outcome {
    let mut tree = String::new();
    ast.dump(text, ast.root(), &mut tree);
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

#[test]
fn syntax() {
    let corpus = Suite::Syntax.corpus();
    corpus.check(Mode::from_env(), |name, text| {
        vec![outcome(name, text, &Ast::parse(text))]
    });
}

#[test]
fn manifest() {
    let corpus = Suite::Manifest.corpus();
    corpus.check(Mode::from_env(), |name, text| {
        vec![outcome(name, text, &Ast::parse_manifest(text))]
    });
}
