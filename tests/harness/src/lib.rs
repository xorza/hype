//! What the tests of both compilers read cases and executables by: a corpus is a folder of
//! cases with the expected output of each in a file beside it. One test per folder runs every
//! case and lists every mismatch, and writes nothing; with `HYPE_BLESS=1` set it rewrites the
//! expectations instead, to be read in the diff. As rustc's UI tests and rust-analyzer's parser tests.

mod byte_reader;
mod corpus;
mod debug_info;
mod dynamic;
mod executable;
mod fixture;
pub mod metrics;
mod mismatch;
mod mutator;
mod pdb;
mod pdb_types;
mod remove_folder;
mod repository;
mod scratch;
mod settled;
pub mod sha256;
mod side_by_side;
mod suite;

pub use crate::corpus::{Checked, Corpus, Expected, Mode, Outcome, tell, test_name};
pub use crate::debug_info::{
    DebugCall, DebugFunction, DebugInfo, DebugPlace, DebugRow, DebugVariable,
};
pub use crate::dynamic::Dynamic;
pub use crate::executable::{Executable, Section, Segment, Signature, Stated};
pub use crate::fixture::Fixture;
pub use crate::mismatch::{ENDED_BY_A_SIGNAL, Mismatch, MismatchKind, NOT_ENDED};
pub use crate::mutator::Mutator;
pub use crate::pdb::{Pdb, PdbCall, PdbFunction, PdbPlace, PdbVariable};
pub use crate::pdb_types::{PdbLayout, PdbTypes};
pub use crate::remove_folder::remove_folder;
pub use crate::repository::{hype_files, is_hon_path, repository, with_root, without_root};
pub use crate::scratch::Scratch;
pub use crate::settled::{Question, Settled, SettledCases, left_out};
pub use crate::side_by_side::side_by_side;
pub use crate::suite::{Suite, cases_folder};
