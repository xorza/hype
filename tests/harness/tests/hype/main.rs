//! The compilers as they are run: the executable, a package on disk, what it prints and the status it ends with.
//! `cargo gate-test` runs what asks the bootstrap, and `cargo gate-self`, a lane of its own, what asks the compiler in
//! Hype, which it builds: the ignored tests.

use std::path::Path;
use std::sync::LazyLock;

use harness::Scratch;

mod asked;
mod beside;
mod bootstrap;
mod commands;
mod compared;
mod compiler;
mod debug_info;
mod debugger;
mod examples;
mod formatter;
mod host;
mod images;
mod kept;
mod layers;
mod libraries;
mod limits;
mod lsp;
mod messages;
mod mutants;
mod processes;
mod processor;
mod program;
mod random;
mod random_calls;
mod random_program;
mod refactorings;
mod releases;
mod run;
mod run_and_test;
mod secrets;
mod soundness;
mod suites;
mod texts;

/// A test function is handed nothing, so what they share is a static.
static SCRATCH: LazyLock<Scratch> =
    LazyLock::new(|| Scratch::lock(Path::new(env!("CARGO_TARGET_TMPDIR"))));
