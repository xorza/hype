//! The compilers as they are run: the executable, a package on disk, what it prints and the status it ends with.
//! `cargo gate-test` runs what asks the bootstrap. The ignored tests are of other lanes: `cargo gate-self` runs what asks the
//! compiler in Hype, which it builds, and `cargo gate-changed` what asks either of changed copies of the cases.

use std::path::Path;
use std::sync::LazyLock;

use harness::Scratch;

mod all_packages;
mod asked;
mod beside;
mod bootstrap;
mod cache;
mod changed;
mod commands;
mod compared;
mod compiler;
mod debug_info;
mod debugger;
mod earlier;
mod examples;
mod files;
mod formatter;
mod host;
mod images;
mod kept;
mod layers;
mod libraries;
mod limits;
mod lsp;
mod messages;
mod of_c;
mod processes;
mod processor;
mod program;
mod random;
mod random_calls;
mod random_program;
mod readmes;
mod releases;
mod run;
mod run_and_test;
mod running;
mod secrets;
mod settled;
mod slots;
mod suites;
mod sweep;
mod texts;
mod validator;

/// A test function is handed nothing, so what they share is a static.
static SCRATCH: LazyLock<Scratch> =
    LazyLock::new(|| Scratch::lock(Path::new(env!("CARGO_TARGET_TMPDIR"))));
