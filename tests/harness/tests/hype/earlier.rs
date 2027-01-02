//! What a run of the tests takes of those before it on the machine.

use std::path::{Path, PathBuf};
use std::{env, fs};

use harness::remove_folder;

use crate::SCRATCH;
use crate::compiler::is_whole_run;

/// Whether this run takes what earlier ones left. One of CI and one with `HYPE_RERUN=1` start anew, and leave it for the next.
pub(crate) fn takes_earlier() -> bool {
    !is_whole_run() && env::var_os("HYPE_RERUN").is_none_or(|value| value != "1")
}

/// The folder of that name, with what an earlier run left there where this one takes it. To be asked for once a process.
pub(crate) fn kept_folder(name: &str) -> PathBuf {
    let folder = SCRATCH.kept(name);
    make_folder(&folder, takes_earlier());
    folder
}

fn make_folder(folder: &Path, takes_earlier: bool) {
    if !takes_earlier && folder.exists() {
        remove_folder(folder);
    }
    fs::create_dir_all(folder).unwrap();
}

#[test]
fn a_folder_that_is_kept_is_emptied_where_nothing_earlier_is_taken() {
    let folder = SCRATCH.folder("kept_or_not", &[("a", b"1")]).join("in");
    let file = folder.join("file");
    make_folder(&folder, true);
    fs::write(&file, "").unwrap();
    make_folder(&folder, true);
    assert!(file.exists());
    make_folder(&folder, false);
    assert!(folder.exists());
    assert!(!file.exists());
}
